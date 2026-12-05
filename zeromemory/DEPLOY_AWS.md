# Deploying Church of Zero Memory on AWS

Target architecture (one region, two AZs):

```
browser ──HTTPS──► CloudFront (app.example.com, ACM cert in us-east-1, response-headers policy)
                     ├── default behaviour ──► S3 bucket (web build, private, Origin Access Control)
                     └── /api/*  ───────────► ALB (api-origin.example.com, HTTPS, ACM cert in region)
                                                └──► ECS Fargate service "zeromemory-api" (ONE task, private subnets, port 8080)
                                                        ├──► RDS PostgreSQL 16 (private subnets, TLS verify-full)
                                                        └──► (optional) GPU EC2 host: voice-engine :8000 + Ollama :11434 (section 8b)
Secrets Manager: DATABASE_URL, DEMO_ADMIN_PASSWORD      ECR: zeromemory-api image   CloudWatch Logs: /ecs/zeromemory-api
```

**Where the models run.** The API runs fine on Fargate, but faster-whisper, Chatterbox and Ollama need a
GPU for the 1.2 s first-audio target, and Fargate has no GPUs. Three honest options:
1. **Self-host (recommended).** The product promise is "runs entirely on your machine": `docker compose up`
   on a box you own keeps voices and conversations off any cloud. Use this guide only if you want a shared
   instance.
2. **AWS with a GPU host** (section 8b): one `g5.xlarge` / `g6.xlarge` (NVIDIA A10G / L4) in a private
   subnet runs the voice-engine and Ollama containers; the API task reaches them over the VPC. Conversation
   audio and text then transit (never persist on) AWS-hosted machines you control.
3. **Public demo without models**: `ZEROMEMORY_ENGINE_MODE=sim` (the default below). Deterministic sim
   engines, no GPU, the whole UI works.

**Exactly one API task.** Tickets, the call registry (one call per user, `ZEROMEMORY_MAX_CALLS`), the
Vow's live byte counts and wipe counter all live in the API process's RAM by design (nothing about a call
may touch a shared store). Two tasks would split that state: a ticket minted on one task fails on the
other, the per-user and global call limits stop holding, and The Vow would show half the truth. So the
service runs `desiredCount 1` and deploys with `minimumHealthyPercent 0 / maximumPercent 100` (a few
seconds of downtime per deploy; on SIGTERM every open call is wiped and gets its receipt, close code 1001).

The browser only ever talks to `https://app.example.com`, so the API's CSRF `Origin` check and the
`SameSite=Lax` cookie work unchanged: `APP_ORIGIN=https://app.example.com`, `COOKIE_SECURE=true`.
Client IP for the login throttle: CloudFront appends the viewer IP to `X-Forwarded-For`, the ALB appends
the CloudFront edge IP, so `ZEROMEMORY_TRUSTED_PROXY_HOPS=2`. The ALB security group only admits the
CloudFront origin-facing prefix list, so nobody can bypass CloudFront and forge those hops.

All commands are AWS CLI v2 (bash). Replace the values in the first block; every later command uses them.
Each `create` call prints an id that the next steps capture with `--query ... --output text`.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export AWS_ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=zeromemory
export APP_DOMAIN=app.example.com            # what users open (CloudFront)
export API_ORIGIN_DOMAIN=api-origin.example.com   # ALB origin name (only CloudFront uses it)
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ  # Route 53 zone for example.com
export WEB_BUCKET=${APP}-web-${AWS_ACCOUNT_ID}
export DB_PASSWORD=$(openssl rand -base64 30 | tr -dc 'A-Za-z0-9' | head -c 32)
export DEMO_ADMIN_PASSWORD=$(openssl rand -base64 24 | tr -dc 'A-Za-z0-9' | head -c 20)   # >= 12 chars
```

## 1. Networking (VPC, subnets, NAT, security groups)

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames '{"Value":true}'

AZ1=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[0].ZoneName' --output text)
AZ2=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[1].ZoneName' --output text)
PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

# One NAT gateway (tasks pull from ECR and read Secrets Manager). Use one per AZ for production HA,
# or replace with VPC interface endpoints (ecr.api, ecr.dkr, logs, secretsmanager + S3 gateway).
EIP=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2

# Security groups: CloudFront -> ALB:443 -> tasks:8080 -> RDS:5432
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "ALB from CloudFront" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
TASK_SG=$(aws ec2 create-security-group --group-name $APP-api --description "API tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 8080 --source-group $ALB_SG
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "RDS from API" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
```

## 2. RDS PostgreSQL 16

```bash
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description "$APP private" \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-instance --db-instance-identifier $APP-db --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.micro --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --db-name zeromemory --master-username zeromemory --master-user-password "$DB_PASSWORD" \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP-db
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP-db \
  --query 'DBInstances[0].Endpoint.Address' --output text)
```

Force TLS on the server side (optional, recommended): create a parameter group with `rds.force_ssl=1`.
The API image ships the RDS CA bundle at `/etc/ssl/certs/rds-global-bundle.pem`, so the connection
string below verifies the server certificate and host name.

## 3. Secrets Manager

```bash
DB_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://zeromemory:${DB_PASSWORD}@${DB_HOST}:5432/zeromemory?sslmode=verify-full&sslrootcert=/etc/ssl/certs/rds-global-bundle.pem" \
  --query ARN --output text)
ADMIN_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/demo-admin-password \
  --secret-string "$DEMO_ADMIN_PASSWORD" --query ARN --output text)
```

## 4. ECR and the API image

Docker is needed on the machine that runs this step (or use CodeBuild).

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --image-tag-mutability IMMUTABLE
aws ecr get-login-password | docker login --username AWS --password-stdin $AWS_ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
export IMAGE=$AWS_ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$(git rev-parse --short HEAD)
docker build --platform linux/arm64 -t $IMAGE ./api
docker push $IMAGE
```

## 5. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
# Execution role: pull image, write logs, read the two secrets (nothing else).
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name $APP-exec --policy-name read-secrets --policy-document "{
  \"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",
  \"Resource\":[\"$DB_SECRET_ARN\",\"$ADMIN_SECRET_ARN\"]}]}"
# Task role: the API calls no AWS APIs, so it gets no permissions.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
EXEC_ROLE_ARN=$(aws iam get-role --role-name $APP-exec --query Role.Arn --output text)
TASK_ROLE_ARN=$(aws iam get-role --role-name $APP-task --query Role.Arn --output text)
```

## 6. ACM certificates

```bash
# Regional cert for the ALB origin name
ALB_CERT_ARN=$(aws acm request-certificate --domain-name $API_ORIGIN_DOMAIN --validation-method DNS \
  --query CertificateArn --output text)
# CloudFront cert must live in us-east-1
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $APP_DOMAIN --validation-method DNS \
  --query CertificateArn --output text)
# Create the DNS validation records (repeat for $CF_CERT_ARN with --region us-east-1):
aws acm describe-certificate --certificate-arn $ALB_CERT_ARN \
  --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
#   -> UPSERT that CNAME in Route 53 (aws route53 change-resource-record-sets ...), then:
aws acm wait certificate-validated --certificate-arn $ALB_CERT_ARN
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
```

## 7. ALB

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /healthz --health-check-interval-seconds 15 --healthy-threshold-count 2 \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN \
  --attributes Key=deregistration_delay.timeout_seconds,Value=20
aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT_ARN \
  --default-actions Type=forward,TargetGroupArn=$TG_ARN
# Calls are WebSockets: the API pings every 5 s, so the 60 s default idle timeout already holds; 120 s
# leaves headroom for slow mobile links. Keep ALB access logs OFF (the default): they record the full
# request line, including the call ticket in the WebSocket query string.
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true Key=idle_timeout.timeout_seconds,Value=120
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{
  \"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$API_ORIGIN_DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 8. ECS Fargate: cluster, task definition, service

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<JSON
{
  "family": "$APP-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "runtimePlatform": {"cpuArchitecture": "ARM64", "operatingSystemFamily": "LINUX"},
  "cpu": "512", "memory": "1024",
  "executionRoleArn": "$EXEC_ROLE_ARN",
  "taskRoleArn": "$TASK_ROLE_ARN",
  "containerDefinitions": [{
    "name": "api",
    "image": "$IMAGE",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "ZEROMEMORY_BIND", "value": "0.0.0.0:8080"},
      {"name": "APP_ORIGIN", "value": "https://$APP_DOMAIN"},
      {"name": "COOKIE_SECURE", "value": "true"},
      {"name": "ZEROMEMORY_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "ZEROMEMORY_SEED_DEMO", "value": "true"},
      {"name": "DEMO_ADMIN_EMAIL", "value": "admin@zeromemory.dev"},
      {"name": "ZEROMEMORY_ENGINE_MODE", "value": "${ENGINE_MODE:-sim}"},
      {"name": "ZEROMEMORY_OLLAMA_URL", "value": "http://${GPU_HOST_IP:-127.0.0.1}:11434"},
      {"name": "ZEROMEMORY_VOICE_ENGINE_URL", "value": "http://${GPU_HOST_IP:-127.0.0.1}:8000"},
      {"name": "ZEROMEMORY_MAX_CALLS", "value": "2"},
      {"name": "ZEROMEMORY_WIPE_UNLOADS_MODEL", "value": "true"},
      {"name": "LOG_FORMAT", "value": "json"},
      {"name": "RUST_LOG", "value": "info"}
    ],
    "stopTimeout": 15,
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_SECRET_ARN"},
      {"name": "DEMO_ADMIN_PASSWORD", "valueFrom": "$ADMIN_SECRET_ARN"}
    ],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/zeromemory-api", "healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 30},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
JSON
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json \
  --query taskDefinition.taskDefinitionArn --output text)

aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF_ARN \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$TASK_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60 \
  --deployment-configuration "deploymentCircuitBreaker={enable=true,rollback=true},maximumPercent=100,minimumHealthyPercent=0"
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run at API start-up (embedded sqlx migrations); the demo seed is idempotent and takes a
Postgres advisory lock. One task means the in-memory login throttle is exact (10/min per IP + email).
The API disables its own core dumps and ptrace (`RLIMIT_CORE=0`, `PR_SET_DUMPABLE=0`) at start, which
matters on Fargate because task definitions there cannot set the `core` ulimit. Fargate tasks have no swap.

## 8b. Optional: GPU host for the voice-engine and Ollama

```bash
# Ubuntu Deep Learning AMI (NVIDIA driver + Docker + NVIDIA Container Toolkit preinstalled).
GPU_AMI=$(aws ssm get-parameter --name /aws/service/deeplearning/ami/x86_64/base-oss-nvidia-driver-gpu-ubuntu-22.04/latest/ami-id \
  --query Parameter.Value --output text)
GPU_SG=$(aws ec2 create-security-group --group-name $APP-gpu --description "voice-engine + ollama" --vpc-id $VPC_ID \
  --query GroupId --output text)
# Only the API tasks may reach the engines (no auth on them, by design: internal network only).
aws ec2 authorize-security-group-ingress --group-id $GPU_SG --protocol tcp --port 8000 --source-group $TASK_SG
aws ec2 authorize-security-group-ingress --group-id $GPU_SG --protocol tcp --port 11434 --source-group $TASK_SG
GPU_ID=$(aws ec2 run-instances --image-id $GPU_AMI --instance-type g6.xlarge --subnet-id $PRIV1 \
  --security-group-ids $GPU_SG --metadata-options HttpTokens=required \
  --block-device-mappings 'DeviceName=/dev/sda1,Ebs={VolumeSize=150,VolumeType=gp3,Encrypted=true}' \
  --tag-specifications "ResourceType=instance,Tags=[{Key=Name,Value=$APP-gpu}]" --query 'Instances[0].InstanceId' --output text)
export GPU_HOST_IP=$(aws ec2 describe-instances --instance-ids $GPU_ID --query 'Reservations[0].Instances[0].PrivateIpAddress' --output text)
export ENGINE_MODE=local
```

On the host (SSM Session Manager, no SSH): copy the repo, uncomment the `deploy:` GPU blocks for
`voice-engine` and `ollama` in `docker-compose.yml`, publish their ports on the private IP only
(`"${GPU_HOST_IP}:8000:8000"`, `"${GPU_HOST_IP}:11434:11434"`), then
`VOICE_TORCH_INDEX=https://download.pytorch.org/whl/cu124 docker compose --profile ollama up -d --build voice-engine ollama ollama-pull` (the `ollama`
services sit behind a compose profile because locally the LLM runs natively by default).
Turn swap off on the host (`swapoff -a`) and keep `OLLAMA_DEBUG` unset (it logs prompts). Re-register the
task definition (section 8 heredoc, now with `ENGINE_MODE=local` and `GPU_HOST_IP` set) and update the service.
One A10G/L4 holds about 2 concurrent calls inside the latency target: keep `ZEROMEMORY_MAX_CALLS=2`.

## 9. Web build: S3 + CloudFront (with response-headers policy)

```bash
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $WEB_BUCKET \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'

(cd web && npm ci && npm run build)
aws s3 sync web/dist/assets s3://$WEB_BUCKET/assets --delete --cache-control "public,max-age=31536000,immutable"
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude "assets/*" --cache-control "no-cache"

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

# Security headers at the edge (same policy as web/nginx.conf; HSTS on since this is HTTPS).
# No script hash needed: index.html has no inline script (theme bootstrap is /theme-init.js).
cat > /tmp/headers.json <<'JSON'
{
  "Name": "zeromemory-security-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; worker-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; media-src 'self' blob:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": true, "Preload": false}
  },
  "CustomHeadersConfig": {"Quantity": 1, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(self), geolocation=(), payment=()", "Override": true}
  ]}
}
JSON
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers.json \
  --query ResponseHeadersPolicy.Id --output text)

# Managed policies: CachingOptimized (static), CachingDisabled + AllViewerExceptHostHeader (API: forwards
# cookies, query strings and the Origin header the CSRF and WebSocket upgrade checks need, plus the
# Sec-WebSocket-* headers; CloudFront proxies WebSockets on any behaviour that forwards them).
# Do not enable CloudFront standard/real-time logs for /api/*: they record cs-uri-query (call tickets).
CACHE_OPT=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_OFF=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ORIGIN_ALL_EXCEPT_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/dist.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Aliases": {"Quantity": 1, "Items": ["$APP_DOMAIN"]},
  "DefaultRootObject": "index.html",
  "Enabled": true, "HttpVersion": "http2and3", "PriceClass": "PriceClass_100",
  "Comment": "Church of Zero Memory web + API",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$API_ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60}}
  ]},
  "DefaultCacheBehavior": {"TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
  "CacheBehaviors": {"Quantity": 1, "Items": [
    {"PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
     "CachePolicyId": "$CACHE_OFF", "OriginRequestPolicyId": "$ORIGIN_ALL_EXCEPT_HOST",
     "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
     "AllowedMethods": {"Quantity": 7, "Items": ["GET","HEAD","OPTIONS","PUT","POST","PATCH","DELETE"],
                        "CachedMethods": {"Quantity": 2, "Items": ["GET","HEAD"]}}}
  ]},
  "CustomErrorResponses": {"Quantity": 1, "Items": [
    {"ErrorCode": 403, "ResponsePagePath": "/index.html", "ResponseCode": "200", "ErrorCachingMinTTL": 0}
  ]}
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/dist.json --query Distribution.Id --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy "{
  \"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",\"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},
  \"Action\":\"s3:GetObject\",\"Resource\":\"arn:aws:s3:::$WEB_BUCKET/*\",
  \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::$AWS_ACCOUNT_ID:distribution/$DIST_ID\"}}}]}"

aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{
  \"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$APP_DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
```

The 403 -> `/index.html` mapping gives SPA deep links (S3 returns 403 for unknown keys under OAC). It
only applies to the S3 origin in practice: the API returns problem+json 401/404/409/422 (keep domain endpoints off 403),
except the CSRF rejection, which a browser on `$APP_DOMAIN` never triggers.

Smoke test: `curl -sI https://$APP_DOMAIN/ | grep -i content-security-policy` and sign in as
`admin@zeromemory.dev` with the password from `$APP/demo-admin-password`
(`aws secretsmanager get-secret-value --secret-id $APP/demo-admin-password --query SecretString --output text`).

## 10. Deploying a new version

```bash
export IMAGE=$AWS_ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$(git rev-parse --short HEAD)
docker build --platform linux/arm64 -t $IMAGE ./api && docker push $IMAGE
sed -i "s#\"image\": \".*\"#\"image\": \"$IMAGE\"#" /tmp/taskdef.json
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query taskDefinition.taskDefinitionArn --output text)
aws ecs update-service --cluster $APP --service $APP-api --task-definition $TASKDEF_ARN
# web
(cd web && npm ci && npm run build)
aws s3 sync web/dist/assets s3://$WEB_BUCKET/assets --cache-control "public,max-age=31536000,immutable"
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude "assets/*" --cache-control "no-cache"
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths "/index.html" "/"
```

## 11. Teardown (reverse order)

```bash
# CloudFront: disable, wait, delete (needs the current ETag each time)
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig > /tmp/dc.json
sed -i 's/"Enabled": true/"Enabled": false/' /tmp/dc.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dc.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_POLICY_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rm s3://$WEB_BUCKET --recursive && aws s3api delete-bucket --bucket $WEB_BUCKET

# GPU host (if you created one in 8b)
aws ec2 terminate-instances --instance-ids $GPU_ID && aws ec2 wait instance-terminated --instance-ids $GPU_ID
aws ec2 delete-security-group --group-id $GPU_SG

# ECS + ALB
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
aws ecs delete-cluster --cluster $APP
for td in $(aws ecs list-task-definitions --family-prefix $APP-api --query 'taskDefinitionArns[]' --output text); do
  aws ecs deregister-task-definition --task-definition $td >/dev/null; done
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws ecr delete-repository --repository-name $APP-api --force

# RDS (take a final snapshot unless this was a throwaway)
aws rds modify-db-instance --db-instance-identifier $APP-db --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP-db --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP-db
aws rds delete-db-subnet-group --db-subnet-group-name $APP

# Secrets, IAM, certificates, DNS
aws secretsmanager delete-secret --secret-id $APP/database-url --force-delete-without-recovery
aws secretsmanager delete-secret --secret-id $APP/demo-admin-password --force-delete-without-recovery
aws iam delete-role-policy --role-name $APP-exec --policy-name read-secrets
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-exec
aws iam delete-role --role-name $APP-task
# delete the two Route 53 alias records (change-resource-record-sets with "Action":"DELETE"), then:
aws acm delete-certificate --certificate-arn $ALB_CERT_ARN
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN

# Network
aws ec2 delete-nat-gateway --nat-gateway-id $NAT && aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $DB_SG $TASK_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for sn in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $sn; done
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC_ID
```

## Notes

- `ZEROMEMORY_SEED_DEMO=true` is for the public demo. For real data set it to `false`; then create users out of
  band (there is no user admin UI) and keep the 12-character password minimum.
- Cost drivers at idle: NAT gateway, ALB, 1 Fargate task (0.5 vCPU / 1 GB), db.t4g.micro; the optional
  GPU host dominates everything else (stop it when unused: `aws ec2 stop-instances --instance-ids $GPU_ID`).
- Privacy on AWS: no table can hold a call (The Vow checks it live), the API logs counts only, and ALB /
  CloudFront access logs stay off. RDS holds personas and voice conditionals only; deleted blobs linger
  in dead tuples, WAL and automated snapshots until vacuum and snapshot expiry (ADR section 7).
- Logs are JSON (`LOG_FORMAT=json`): event names and counts only; HTTP spans carry method + route template
  (never the URI, query string, headers or bodies); hyper/h2/reqwest/tungstenite/tower_http/sqlx/axum are
  clamped to `info` whatever `RUST_LOG` says.

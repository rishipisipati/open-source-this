# Deploying Locus on AWS

Target architecture (one region, two AZs):

```
browser ──HTTPS──► CloudFront (app.example.com, ACM cert in us-east-1, response-headers policies)
                     ├── default behaviour ──► S3 bucket (web build, private, Origin Access Control)
                     ├── /embed/* ──────────► S3 index.html (CloudFront Function rewrite; frame-ancestors *)
                     └── /api/*  ───────────► ALB (api-origin.example.com, HTTPS, ACM cert in region)
                                                └──► ECS Fargate service "locus-api" (private subnets, port 8080)
                                                        └──► RDS PostgreSQL 16 (private subnets, TLS verify-full)
Secrets Manager: DATABASE_URL, DEMO_ADMIN_PASSWORD      ECR: locus-api image   CloudWatch Logs: /ecs/locus-api
```

The browser only ever talks to `https://app.example.com`, so the API's CSRF `Origin` check and the
`SameSite=Lax` cookie work unchanged: `APP_ORIGIN=https://app.example.com`, `COOKIE_SECURE=true`.
Client IP for the login throttle and the evaluate rate limit (`POST /api/evaluate` and
`POST /api/public/graphs/{slug}/evaluate` share one bucket per client IP, plus one per signed-in user): CloudFront appends the viewer IP to `X-Forwarded-For`, the ALB appends
the CloudFront edge IP, so `LOCUS_TRUSTED_PROXY_HOPS=2`. The ALB security group only admits the
CloudFront origin-facing prefix list, so nobody can bypass CloudFront and forge those hops.

All commands are AWS CLI v2 (bash). Replace the values in the first block; every later command uses them.
Each `create` call prints an id that the next steps capture with `--query ... --output text`.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export AWS_ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=locus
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
  --db-name locus --master-username locus --master-user-password "$DB_PASSWORD" \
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
  --secret-string "postgres://locus:${DB_PASSWORD}@${DB_HOST}:5432/locus?sslmode=verify-full&sslrootcert=/etc/ssl/certs/rds-global-bundle.pem" \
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
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true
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
  "cpu": "1024", "memory": "2048",
  "executionRoleArn": "$EXEC_ROLE_ARN",
  "taskRoleArn": "$TASK_ROLE_ARN",
  "containerDefinitions": [{
    "name": "api",
    "image": "$IMAGE",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "LOCUS_BIND", "value": "0.0.0.0:8080"},
      {"name": "APP_ORIGIN", "value": "https://$APP_DOMAIN"},
      {"name": "COOKIE_SECURE", "value": "true"},
      {"name": "LOCUS_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "SEED_DEMO", "value": "true"},
      {"name": "DEMO_ADMIN_EMAIL", "value": "admin@locus.dev"},
      {"name": "LOG_FORMAT", "value": "json"},
      {"name": "LOCUS_EVAL_RATE", "value": "20"},
      {"name": "LOCUS_EVAL_BURST", "value": "40"},
      {"name": "RUST_LOG", "value": "info,tower_http=info,sqlx=warn"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_SECRET_ARN"},
      {"name": "DEMO_ADMIN_PASSWORD", "valueFrom": "$ADMIN_SECRET_ARN"}
    ],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/locus-api", "healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 30},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
JSON
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json \
  --query taskDefinition.taskDefinitionArn --output text)

aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF_ARN \
  --desired-count 2 --launch-type FARGATE --platform-version LATEST \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$TASK_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60 \
  --deployment-configuration "deploymentCircuitBreaker={enable=true,rollback=true},maximumPercent=200,minimumHealthyPercent=100"
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run at API start-up (embedded sqlx migrations); the demo seed is idempotent and takes a
Postgres advisory lock, so two tasks starting together are safe. Note: the login
throttle and the evaluate token bucket (20 req/s, burst 40 per client IP, plus per signed-in user) are in-memory per task; with N
tasks the effective limits are N times higher. The math engine is CPU-bound: each task runs at most
`LOCUS_ENGINE_SLOTS` evaluations at once (default: the task's vCPUs) and answers 503 + `Retry-After`
when every slot stays busy for 100 ms, so scale out on CPU utilisation (target tracking at ~60 %):

```bash
aws application-autoscaling register-scalable-target --service-namespace ecs \
  --resource-id service/$APP/$APP-api --scalable-dimension ecs:service:DesiredCount --min-capacity 2 --max-capacity 6
aws application-autoscaling put-scaling-policy --service-namespace ecs --resource-id service/$APP/$APP-api \
  --scalable-dimension ecs:service:DesiredCount --policy-name $APP-api-cpu --policy-type TargetTrackingScaling \
  --target-tracking-scaling-policy-configuration \
  '{"TargetValue":60,"PredefinedMetricSpecification":{"PredefinedMetricType":"ECSServiceAverageCPUUtilization"}}'
```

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
  "Name": "locus-security-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": true, "Preload": false}
  },
  "CustomHeadersConfig": {"Quantity": 1, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true}
  ]}
}
JSON
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers.json \
  --query ResponseHeadersPolicy.Id --output text)

# /embed/* is meant to be iframed by other sites: same headers, but frame-ancestors * and no
# X-Frame-Options (mirrors `location /embed/` in web/nginx.conf). Every other path keeps 'none' + DENY.
cat > /tmp/embed-headers.json <<'JSON'
{
  "Name": "locus-embed-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors *"},
    "ContentTypeOptions": {"Override": true},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": true, "Preload": false}
  },
  "CustomHeadersConfig": {"Quantity": 1, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true}
  ]}
}
JSON
EMBED_HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/embed-headers.json \
  --query ResponseHeadersPolicy.Id --output text)

# /embed/<slug> is an SPA route: rewrite it to /index.html at the edge so the response passes through
# the /embed/* behaviour (and its headers policy) instead of the 403 -> /index.html error page.
cat > /tmp/embed-rewrite.js <<'JS'
function handler(event) { var r = event.request; r.uri = '/index.html'; return r; }
JS
aws cloudfront create-function --name $APP-embed-rewrite --function-code fileb:///tmp/embed-rewrite.js \
  --function-config '{"Comment":"Locus /embed/* -> /index.html","Runtime":"cloudfront-js-2.0"}'
aws cloudfront publish-function --name $APP-embed-rewrite \
  --if-match $(aws cloudfront describe-function --name $APP-embed-rewrite --query ETag --output text)
EMBED_FN_ARN=$(aws cloudfront describe-function --name $APP-embed-rewrite --stage LIVE \
  --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

# Managed policies: CachingOptimized (static), CachingDisabled + AllViewerExceptHostHeader (API: forwards
# cookies, query strings and the Origin header the CSRF check needs).
CACHE_OPT=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_OFF=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ORIGIN_ALL_EXCEPT_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/dist.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Aliases": {"Quantity": 1, "Items": ["$APP_DOMAIN"]},
  "DefaultRootObject": "index.html",
  "Enabled": true, "HttpVersion": "http2and3", "PriceClass": "PriceClass_100",
  "Comment": "Locus web + API",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$API_ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 30}}
  ]},
  "DefaultCacheBehavior": {"TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
  "CacheBehaviors": {"Quantity": 2, "Items": [
    {"PathPattern": "/embed/*", "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
     "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$EMBED_HEADERS_POLICY_ID",
     "FunctionAssociations": {"Quantity": 1, "Items": [{"EventType": "viewer-request", "FunctionARN": "$EMBED_FN_ARN"}]},
     "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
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

The API sets its own `Cache-Control` on thumbnails (`private, max-age=86400`, `?v={revision}` busts it)
and example images (`public, max-age=86400`); everything else is `no-store`. Responses are gzip-compressed
by the API and by CloudFront (`Compress: true`).

Smoke test: `curl -sI https://$APP_DOMAIN/ | grep -i content-security-policy` (expect `frame-ancestors 'none'`),
`curl -sI https://$APP_DOMAIN/embed/x | grep -i content-security-policy` (expect `frame-ancestors *`, no
`X-Frame-Options`), `curl -s https://$APP_DOMAIN/api/examples | head -c 200`, and sign in as
`admin@locus.dev` with the password from `$APP/demo-admin-password`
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
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths "/index.html" "/" "/embed/*"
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
aws cloudfront delete-response-headers-policy --id $EMBED_HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $EMBED_HEADERS_POLICY_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-embed-rewrite \
  --if-match $(aws cloudfront describe-function --name $APP-embed-rewrite --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rm s3://$WEB_BUCKET --recursive && aws s3api delete-bucket --bucket $WEB_BUCKET

# ECS + ALB
aws application-autoscaling deregister-scalable-target --service-namespace ecs \
  --resource-id service/$APP/$APP-api --scalable-dimension ecs:service:DesiredCount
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

- `SEED_DEMO=true` is for the public demo. For real data set it to `false`; then create users out of
  band (there is no user admin UI) and keep the 12-character password minimum.
- Cost drivers at idle: NAT gateway, ALB, 2 Fargate tasks (1 vCPU / 2 GB, sized for the math engine), db.t4g.micro.
- `POST /api/evaluate` is a public, documented API (no session, no Origin check, CORS app-origin only).
  `POST /api/public/graphs/{slug}/evaluate` (shared links and embeds) has the same bounds and also enforces
  the link's assessment profile in the engine (disabled features answer `disabled_feature`, POIs stripped).
  Its abuse bounds live in the API: 1 MiB bodies (413), <= 100 expressions, <= 500 characters each (422),
  300 ms deadline, CPU slots (503) and the per-user/IP token bucket (429). If you expose it to third-party
  servers at volume, add an AWS WAF rate-based rule on `/api/evaluate` and `/api/public/graphs/*/evaluate` in front of CloudFront as well.
- Logs are JSON (`LOG_FORMAT=json`) with `tower_http` request spans; no request bodies or cookies are logged.

# Deploying Tranche on AWS

Target architecture (one region, plus us-east-1 for the CloudFront certificate):

```
            https://cap.example.com  (Route 53 alias)
                        │
                  CloudFront (ACM cert in us-east-1)
           ┌────────────┴──────────────┐
  default behavior: S3 (OAC)     /api/*  behavior: ALB origin (no cache,
  built SPA, SPA rewrite fn      all viewer headers/cookies forwarded)
                                        │  https://origin.cap.example.com
                                  ALB (ACM cert, regional) ── only CloudFront + secret header
                                        │  :8080
                           ECS Fargate service "tranche-api" (private subnets)
                                        │  :5432, TLS
                                RDS for PostgreSQL 16 (private subnets)
```

Why `/api` goes through CloudFront: the browser sees one origin, so the `tranche_session` cookie is first-party (`SameSite=Lax`, `HttpOnly`, `Secure`), the API's CSRF check sees `Origin: https://cap.example.com`, and no CORS is needed.

All commands are AWS CLI v2 in bash. Replace the values in **Variables**. Every resource is tagged `app=tranche` so teardown can find it.

---

## 0. Variables and prerequisites

```bash
export AWS_REGION=eu-west-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=tranche
export DOMAIN=cap.example.com              # what users type
export ORIGIN_DOMAIN=origin.cap.example.com # ALB origin name used by CloudFront
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ # Route 53 zone for example.com
export TAGS="Key=app,Value=$APP"
export IMAGE_TAG=$(git rev-parse --short HEAD)
```

You need: Docker with buildx, Node 22 (to build the web app), and permissions for VPC, EC2, RDS, ECR, ECS, ELBv2, IAM, Secrets Manager, ACM, S3, CloudFront, AWS WAF (wafv2, us-east-1), Route 53 and CloudWatch Logs; `jq` for the update and teardown steps.

## 1. Network: VPC, subnets, routing

Two public subnets (ALB, NAT) and two private subnets (ECS tasks, RDS) across two AZs.

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{$TAGS},{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames

read AZ1 AZ2 < <(aws ec2 describe-availability-zones --query 'AvailabilityZones[0:2].ZoneName' --output text)
mk_subnet() { aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block $1 --availability-zone $2 \
  --tag-specifications "ResourceType=subnet,Tags=[{$TAGS},{Key=Name,Value=$APP-$3}]" --query Subnet.SubnetId --output text; }
PUB1=$(mk_subnet 10.40.0.0/24  $AZ1 public-a);  PUB2=$(mk_subnet 10.40.1.0/24  $AZ2 public-b)
PRIV1=$(mk_subnet 10.40.10.0/24 $AZ1 private-a); PRIV2=$(mk_subnet 10.40.11.0/24 $AZ2 private-b)

IGW=$(aws ec2 create-internet-gateway --tag-specifications "ResourceType=internet-gateway,Tags=[{$TAGS}]" \
  --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID

PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --tag-specifications "ResourceType=route-table,Tags=[{$TAGS}]" \
  --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

# NAT so private tasks can pull from ECR and reach Secrets Manager / CloudWatch.
# (Cheaper alternative: VPC interface endpoints for ecr.api, ecr.dkr, secretsmanager, logs + an S3 gateway endpoint.)
EIP=$(aws ec2 allocate-address --domain vpc --tag-specifications "ResourceType=elastic-ip,Tags=[{$TAGS}]" --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP \
  --tag-specifications "ResourceType=natgateway,Tags=[{$TAGS}]" --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --tag-specifications "ResourceType=route-table,Tags=[{$TAGS}]" \
  --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2
```

## 2. Security groups

```bash
mk_sg() { aws ec2 create-security-group --vpc-id $VPC_ID --group-name $1 --description "$2" \
  --tag-specifications "ResourceType=security-group,Tags=[{$TAGS}]" --query GroupId --output text; }
ALB_SG=$(mk_sg $APP-alb "Tranche ALB: HTTPS from CloudFront only")
API_SG=$(mk_sg $APP-api "Tranche API tasks: 8080 from the ALB")
DB_SG=$(mk_sg  $APP-db  "Tranche RDS: 5432 from the API")

# Only CloudFront's origin-facing ranges may reach the ALB.
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
aws ec2 authorize-security-group-ingress --group-id $API_SG --protocol tcp --port 8080 --source-group $ALB_SG
aws ec2 authorize-security-group-ingress --group-id $DB_SG  --protocol tcp --port 5432 --source-group $API_SG
```

## 3. RDS for PostgreSQL 16

```bash
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description "Tranche" \
  --subnet-ids $PRIV1 $PRIV2 --tags $TAGS

DB_PASSWORD=$(openssl rand -base64 32 | tr -d '/+=' | cut -c1-32)
aws rds create-db-instance --db-instance-identifier $APP-db \
  --engine postgres --engine-version 16 --db-instance-class db.t4g.small \
  --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --db-name tranche --master-username tranche --master-user-password "$DB_PASSWORD" \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot --tags $TAGS
aws rds wait db-instance-available --db-instance-identifier $APP-db
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP-db \
  --query 'DBInstances[0].Endpoint.Address' --output text)
```

RDS for PostgreSQL 15+ enforces TLS (`rds.force_ssl=1`); the API uses rustls, so append `sslmode=require` (encrypts, does not pin the RDS CA). The `citext` extension the migration creates is available on RDS by default.

For production use Multi-AZ (`--multi-az`) and a larger class; a 50-user team fits comfortably on `db.t4g.small`.

## 4. Secrets Manager

The task definition injects these as environment variables at start-up; nothing secret lives in the task definition or the image.

```bash
DB_URL_ARN=$(aws secretsmanager create-secret --name $APP/database-url --tags $TAGS \
  --secret-string "postgres://tranche:${DB_PASSWORD}@${DB_HOST}:5432/tranche?sslmode=require" \
  --query ARN --output text)

# argon2id PHC hash of the first admin's password (never the plaintext). Built locally from the image:
ADMIN_HASH=$(docker run --rm -e TRANCHE_PASSWORD='choose-a-long-password' tranche-api:local hash-password)
ADMIN_HASH_ARN=$(aws secretsmanager create-secret --name $APP/admin-password-hash --tags $TAGS \
  --secret-string "$ADMIN_HASH" --query ARN --output text)
unset DB_PASSWORD
```

`TRANCHE_ADMIN_PASSWORD_HASH` is only used when the `users` table is empty (first boot). Later users come from the CLI (step 11).

## 5. ECR: build and push the API image

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --encryption-configuration encryptionType=AES256 --tags $TAGS
ECR=$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
aws ecr get-login-password | docker login --username AWS --password-stdin $ECR

# Build context is ./api; SQLX_OFFLINE=true uses the committed .sqlx data (no DB needed to build).
docker buildx build --platform linux/arm64 -t $ECR/$APP-api:$IMAGE_TAG --push ./api
```

(Use `linux/amd64` and `cpuArchitecture: X86_64` below if you prefer x86.)

## 6. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'EOF'
{ "Version": "2012-10-17",
  "Statement": [{ "Effect": "Allow", "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }] }
EOF
# Execution role: pull from ECR, write logs, read the two secrets.
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json --tags $TAGS
aws iam attach-role-policy --role-name $APP-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
cat > /tmp/secrets-policy.json <<EOF
{ "Version": "2012-10-17",
  "Statement": [{ "Effect": "Allow", "Action": "secretsmanager:GetSecretValue",
                  "Resource": ["$DB_URL_ARN", "$ADMIN_HASH_ARN"] }] }
EOF
aws iam put-role-policy --role-name $APP-exec --policy-name read-secrets --policy-document file:///tmp/secrets-policy.json

# Task role: the app calls no AWS APIs; this role exists only so `ecs execute-command` can be enabled.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json --tags $TAGS
cat > /tmp/ssm-exec.json <<'EOF'
{ "Version": "2012-10-17",
  "Statement": [{ "Effect": "Allow", "Resource": "*", "Action": [
      "ssmmessages:CreateControlChannel", "ssmmessages:CreateDataChannel",
      "ssmmessages:OpenControlChannel", "ssmmessages:OpenDataChannel" ] }] }
EOF
aws iam put-role-policy --role-name $APP-task --policy-name ecs-exec --policy-document file:///tmp/ssm-exec.json
```

## 7. Certificates (ACM)

```bash
# Regional cert for the ALB origin name (same region as the ALB).
ALB_CERT=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN --validation-method DNS --tags $TAGS \
  --query CertificateArn --output text)
# CloudFront certs must live in us-east-1.
CF_CERT=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --tags $TAGS \
  --query CertificateArn --output text)

# Create the DNS validation records (repeat for each cert / region):
for pair in "$AWS_REGION $ALB_CERT" "us-east-1 $CF_CERT"; do set -- $pair
  REC=$(aws acm describe-certificate --region $1 --certificate-arn $2 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord' --output json)
  aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
    \"ResourceRecordSet\":{\"Name\":$(echo $REC | jq .Name),\"Type\":\"CNAME\",\"TTL\":300,
    \"ResourceRecords\":[{\"Value\":$(echo $REC | jq .Value)}]}}]}"
  aws acm wait certificate-validated --region $1 --certificate-arn $2
done
```

## 8. ALB, target group, HTTPS listener

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --tags $TAGS --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)

TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /healthz --health-check-interval-seconds 15 \
  --healthy-threshold-count 2 --unhealthy-threshold-count 3 --tags $TAGS \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN \
  --attributes Key=deregistration_delay.timeout_seconds,Value=20

# Default action 403; only requests carrying CloudFront's secret header are forwarded.
ORIGIN_SECRET=$(openssl rand -hex 24)
LISTENER=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --certificates CertificateArn=$ALB_CERT --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_SECRET]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN

# Origin DNS name for CloudFront → ALB (matches the ALB cert).
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",
  \"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 9. ECS on Fargate: cluster, task definition, service

```bash
aws logs create-log-group --log-group-name /ecs/$APP-api --tags app=$APP
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled --tags key=app,value=$APP

cat > /tmp/taskdef.json <<EOF
{
  "family": "$APP-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "512", "memory": "1024",
  "runtimePlatform": { "cpuArchitecture": "ARM64", "operatingSystemFamily": "LINUX" },
  "executionRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task",
  "containerDefinitions": [{
    "name": "api",
    "image": "$ECR/$APP-api:$IMAGE_TAG",
    "essential": true,
    "command": ["serve"],
    "portMappings": [{ "containerPort": 8080, "protocol": "tcp" }],
    "environment": [
      { "name": "TRANCHE_BIND", "value": "0.0.0.0:8080" },
      { "name": "TRANCHE_PUBLIC_URL", "value": "https://$DOMAIN" },
      { "name": "TRANCHE_ADMIN_USERNAME", "value": "admin" },
      { "name": "TRANCHE_SEED_DEMO", "value": "false" },
      { "name": "TRANCHE_TRUSTED_PROXY_HOPS", "value": "2" },
      { "name": "TRANCHE_LOGIN_PER_MINUTE", "value": "5" },
      { "name": "TRANCHE_LOG_FORMAT", "value": "json" },
      { "name": "TRANCHE_DB_MAX_CONNECTIONS", "value": "20" },
      { "name": "RUST_LOG", "value": "info,tower_http=info,sqlx=warn" }
    ],
    "secrets": [
      { "name": "DATABASE_URL", "valueFrom": "$DB_URL_ARN" },
      { "name": "TRANCHE_ADMIN_PASSWORD_HASH", "valueFrom": "$ADMIN_HASH_ARN" }
    ],
    "healthCheck": { "command": ["CMD", "/usr/local/bin/tranche", "healthcheck"],
                     "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 30 },
    "readonlyRootFilesystem": true,
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api" } }
  }]
}
EOF
TASKDEF=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json \
  --query 'taskDefinition.taskDefinitionArn' --output text)

aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF \
  --desired-count 2 --launch-type FARGATE --enable-execute-command \
  --deployment-configuration "minimumHealthyPercent=100,maximumPercent=200,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$API_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60 --tags key=app,value=$APP
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Each task runs the embedded migrations at start-up (sqlx takes a Postgres advisory lock, so two tasks starting together are safe), then creates the first admin from the secret if `users` is empty.

`TRANCHE_TRUSTED_PROXY_HOPS=2` is required behind CloudFront + ALB. CloudFront appends the viewer address to `X-Forwarded-For`, and the ALB then appends the CloudFront edge address, so the real client is the 2nd entry from the right. Anything further left was sent by the client and is ignored. With the default of `0`, every request would appear to come from the ALB, and all users would share one throttle bucket per username. A value above 2 would let clients choose their own throttle key.

The throttles are in-process, so their limits apply **per task**. `TRANCHE_LOGIN_PER_MINUTE` (default 5, burst 5) is keyed on (client IP, username), and `TRANCHE_STATUS_PER_MINUTE` (default 120) on the client IP. With N tasks behind the ALB, one client can make up to N× the configured rate, because each task keeps its own buckets: 2× with the 2 tasks above. If the service autoscales, or you want a limit that doesn't depend on the task count, also add the edge rate limit in §10 (the AWS WAF rule on `/api/auth/login`). It counts per viewer IP across all tasks and all usernames.

## 10. Web: S3 + CloudFront with `/api/*` routed to the ALB

```bash
WEB_BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-tagging --bucket $WEB_BUCKET --tagging "TagSet=[{$TAGS}]"

(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"

OAC=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-web,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

# SPA routing for the S3 behavior only (a distribution-wide 404→index.html rule would also
# rewrite the API's problem+json 404s).
cat > /tmp/spa.js <<'EOF'
function handler(event) {
  var r = event.request;
  if (!r.uri.includes('.')) { r.uri = '/index.html'; }
  return r;
}
EOF
aws cloudfront create-function --name $APP-spa-rewrite --function-config Comment="SPA fallback",Runtime=cloudfront-js-2.0 \
  --function-code fileb:///tmp/spa.js
ETAG=$(aws cloudfront describe-function --name $APP-spa-rewrite --query ETag --output text)
aws cloudfront publish-function --name $APP-spa-rewrite --if-match $ETAG
SPA_FN_ARN=$(aws cloudfront describe-function --name $APP-spa-rewrite --stage LIVE \
  --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

# Managed policies: CachingOptimized, CachingDisabled, AllViewerExceptHostHeader (forwards cookies,
# query strings, Origin, If-Match/If-None-Match/Idempotency-Key and every other viewer header).
CACHE_OPT=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_OFF=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ORP_ALL_NO_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

# Security headers for everything CloudFront serves (S3 has no way to add them). These are the
# same as web/nginx.conf in compose, plus HSTS and a CSP. The SPA's only inline script is the
# pre-paint theme snippet in index.html; its hash is computed from the build, so recompute it
# (and update the policy) whenever that snippet changes. Inline style attributes are used by
# components, hence style-src 'unsafe-inline'. Fonts, scripts, styles and the API are all
# same-origin.
THEME_HASH=$(node -e 'const s=require("fs").readFileSync("web/dist/index.html","utf8");const m=s.match(/<script>([\s\S]*?)<\/script>/);if(m)process.stdout.write("sha256-"+require("crypto").createHash("sha256").update(m[1]).digest("base64"))')
CSP="default-src 'self'; script-src 'self' '$THEME_HASH'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"
cat > /tmp/rhp.json <<EOF
{
  "Name": "$APP-security-headers",
  "Comment": "Tranche: X-Frame-Options, nosniff, Referrer-Policy, HSTS, CSP",
  "SecurityHeadersConfig": {
    "FrameOptions": { "FrameOption": "DENY", "Override": true },
    "ContentTypeOptions": { "Override": true },
    "ReferrerPolicy": { "ReferrerPolicy": "same-origin", "Override": true },
    "StrictTransportSecurity": { "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": false, "Preload": false, "Override": true },
    "ContentSecurityPolicy": { "ContentSecurityPolicy": "$CSP", "Override": true }
  }
}
EOF
RHP_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/rhp.json \
  --query ResponseHeadersPolicy.Id --output text)
# Later CSP change: get-response-headers-policy-config → edit → update-response-headers-policy --id $RHP_ID --if-match <ETag>.

# Edge rate limit on sign-in. The API's own throttle is per task (§9), but this rule counts per
# viewer IP across all tasks and usernames. WAF for CloudFront lives in us-east-1 with scope
# CLOUDFRONT. Here it allows 50 POSTs to /api/auth/login per IP per 5 minutes (WAF's minimum
# limit is 10), and over that answers 429 until the rate drops.
cat > /tmp/waf-rules.json <<'EOF'
[{
  "Name": "login-rate-limit",
  "Priority": 0,
  "Statement": { "RateBasedStatement": {
    "Limit": 50, "EvaluationWindowSec": 300, "AggregateKeyType": "IP",
    "ScopeDownStatement": { "ByteMatchStatement": {
      "SearchString": "/api/auth/login", "FieldToMatch": { "UriPath": {} },
      "TextTransformations": [{ "Priority": 0, "Type": "LOWERCASE" }], "PositionalConstraint": "EXACTLY" } } } },
  "Action": { "Block": { "CustomResponse": { "ResponseCode": 429 } } },
  "VisibilityConfig": { "SampledRequestsEnabled": true, "CloudWatchMetricsEnabled": true, "MetricName": "login-rate-limit" }
}]
EOF
read WAF_ARN WAF_ID < <(aws wafv2 create-web-acl --region us-east-1 --scope CLOUDFRONT --name $APP-edge \
  --default-action Allow={} --rules file:///tmp/waf-rules.json \
  --visibility-config SampledRequestsEnabled=true,CloudWatchMetricsEnabled=true,MetricName=$APP-edge \
  --tags $TAGS --query 'Summary.[ARN,Id]' --output text)

cat > /tmp/cf.json <<EOF
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "Tranche",
  "Enabled": true,
  "Aliases": { "Quantity": 1, "Items": ["$DOMAIN"] },
  "DefaultRootObject": "index.html",
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "WebACLId": "$WAF_ARN",
  "ViewerCertificate": { "ACMCertificateArn": "$CF_CERT", "SSLSupportMethod": "sni-only",
                         "MinimumProtocolVersion": "TLSv1.2_2021" },
  "Origins": { "Quantity": 2, "Items": [
    { "Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com",
      "OriginAccessControlId": "$OAC", "S3OriginConfig": { "OriginAccessIdentity": "" } },
    { "Id": "api", "DomainName": "$ORIGIN_DOMAIN",
      "CustomHeaders": { "Quantity": 1, "Items": [{ "HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_SECRET" }] },
      "CustomOriginConfig": { "HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
        "OriginSslProtocols": { "Quantity": 1, "Items": ["TLSv1.2"] }, "OriginReadTimeout": 60 } }
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$RHP_ID",
    "AllowedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] },
    "FunctionAssociations": { "Quantity": 1, "Items": [{ "EventType": "viewer-request", "FunctionARN": "$SPA_FN_ARN" }] }
  },
  "CacheBehaviors": { "Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
    "CachePolicyId": "$CACHE_OFF", "OriginRequestPolicyId": "$ORP_ALL_NO_HOST", "ResponseHeadersPolicyId": "$RHP_ID",
    "AllowedMethods": { "Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
                        "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] } }
  }]}
}
EOF
DIST_ID=$(aws cloudfront create-distribution-with-tags \
  --distribution-config-with-tags "{\"DistributionConfig\":$(cat /tmp/cf.json),\"Tags\":{\"Items\":[{\"Key\":\"app\",\"Value\":\"$APP\"}]}}" \
  --query Distribution.Id --output text)
CF_DNS=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
cat > /tmp/bucket-policy.json <<EOF
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow",
  "Principal": { "Service": "cloudfront.amazonaws.com" }, "Action": "s3:GetObject",
  "Resource": "arn:aws:s3:::$WEB_BUCKET/*",
  "Condition": { "StringEquals": { "AWS:SourceArn": "arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID" } } }] }
EOF
aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy file:///tmp/bucket-policy.json

# Public name → CloudFront (Z2FDTNDATAQYW2 is CloudFront's fixed hosted zone id).
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",
  \"DNSName\":\"$CF_DNS\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
curl -fsS https://$DOMAIN/api/auth/status
# Security headers on the SPA (expect x-frame-options, x-content-type-options, referrer-policy,
# strict-transport-security, content-security-policy):
curl -sSI https://$DOMAIN/ | grep -iE 'x-frame|x-content-type|referrer|strict-transport|content-security'
```

Notes:
- `TRANCHE_PUBLIC_URL` must be exactly `https://$DOMAIN`; the API rejects mutating requests whose `Origin` differs (`403 csrf_rejected`), and the `https` scheme turns on the cookie `Secure` flag.
- The login throttle keys on the client IP taken from the 2nd `X-Forwarded-For` entry from the right (`TRANCHE_TRUSTED_PROXY_HOPS=2`, §9). Entries a client adds to the left are ignored, so the client can't rotate its key by sending its own `X-Forwarded-For`. The WAF rule above adds a limit per viewer IP that doesn't depend on the task count. To tune it, edit `Limit` (requests per `EvaluationWindowSec` per IP) and apply it with `aws wafv2 update-web-acl` (that call needs the current `--lock-token` from `get-web-acl`). Blocked requests appear in the `login-rate-limit` CloudWatch metric.
- The response-headers policy applies to both behaviours. The API's JSON and CSV responses get the same headers, which is harmless. If the SPA's inline theme script changes, a stale CSP hash only stops that script from running: the theme then follows the system setting until you recompute `THEME_HASH` and update the policy (§12).
- CSV import uploads go through CloudFront and the ALB unchanged (limit 10 MB, within both services' limits).

## 11. Admin tasks (one-off ECS tasks)

```bash
NETCFG="awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$API_SG],assignPublicIp=DISABLED}"
run_once() { aws ecs run-task --cluster $APP --launch-type FARGATE --task-definition $TASKDEF \
  --network-configuration "$NETCFG" --overrides "{\"containerOverrides\":[{\"name\":\"api\",$1}]}" \
  --query 'tasks[0].taskArn' --output text; }

# Load the demo companies (Northwind Robotics, Larkspur Bio) into an empty workspace:
run_once '"command":["seed"]'
# Add a member (password via env for this one run; it is visible in the task's overrides, so
# have the user change it, or use `ecs execute-command` with stdin instead):
run_once '"command":["user","add","maya","--display-name","Maya Okafor","--role","member"],"environment":[{"name":"TRANCHE_PASSWORD","value":"temporary-password-123"}]'
# Interactive alternative:
aws ecs execute-command --cluster $APP --task <task-arn> --container api --interactive \
  --command "/usr/local/bin/tranche user set-password maya"
```

## 12. Deploying a new version

```bash
IMAGE_TAG=$(git rev-parse --short HEAD)
docker buildx build --platform linux/arm64 -t $ECR/$APP-api:$IMAGE_TAG --push ./api
sed -i "s#$APP-api:[^\"]*\"#$APP-api:$IMAGE_TAG\"#" /tmp/taskdef.json
TASKDEF=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query 'taskDefinition.taskDefinitionArn' --output text)
aws ecs update-service --cluster $APP --service $APP-api --task-definition $TASKDEF
aws ecs wait services-stable --cluster $APP --services $APP-api

(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
# Only if the inline theme script in web/index.html changed: recompute THEME_HASH and CSP as in §10, then
RHP_ETAG=$(aws cloudfront get-response-headers-policy --id $RHP_ID --query ETag --output text)
aws cloudfront get-response-headers-policy-config --id $RHP_ID --query ResponseHeadersPolicyConfig \
  | jq --arg csp "$CSP" '.SecurityHeadersConfig.ContentSecurityPolicy.ContentSecurityPolicy=$csp' > /tmp/rhp-new.json
aws cloudfront update-response-headers-policy --id $RHP_ID --if-match $RHP_ETAG --response-headers-policy-config file:///tmp/rhp-new.json
```

Migrations are forward-only and run at task start; take an RDS snapshot before releases that change `api/migrations`.

## Alternative: AWS App Runner for the API

App Runner replaces steps 6 (execution part), 8 and 9 with one managed service (HTTPS, scaling, deployments from ECR):

```bash
aws apprunner create-vpc-connector --vpc-connector-name $APP --subnets $PRIV1 $PRIV2 --security-groups $API_SG
# Instance role must allow secretsmanager:GetSecretValue on the two secrets (trust: tasks.apprunner.amazonaws.com);
# access role: AWSAppRunnerServicePolicyForECRAccess (trust: build.apprunner.amazonaws.com).
aws apprunner create-service --service-name $APP-api \
  --source-configuration "{\"AuthenticationConfiguration\":{\"AccessRoleArn\":\"arn:aws:iam::$ACCOUNT_ID:role/$APP-apprunner-ecr\"},
    \"AutoDeploymentsEnabled\":false,\"ImageRepository\":{\"ImageIdentifier\":\"$ECR/$APP-api:$IMAGE_TAG\",\"ImageRepositoryType\":\"ECR\",
    \"ImageConfiguration\":{\"Port\":\"8080\",\"StartCommand\":\"serve\",
      \"RuntimeEnvironmentVariables\":{\"TRANCHE_PUBLIC_URL\":\"https://$DOMAIN\",\"TRANCHE_ADMIN_USERNAME\":\"admin\",\"TRANCHE_LOG_FORMAT\":\"json\",\"TRANCHE_TRUSTED_PROXY_HOPS\":\"2\"},
      \"RuntimeEnvironmentSecrets\":{\"DATABASE_URL\":\"$DB_URL_ARN\",\"TRANCHE_ADMIN_PASSWORD_HASH\":\"$ADMIN_HASH_ARN\"}}}}" \
  --instance-configuration "Cpu=0.5 vCPU,Memory=1 GB,InstanceRoleArn=arn:aws:iam::$ACCOUNT_ID:role/$APP-apprunner-instance" \
  --network-configuration "EgressConfiguration={EgressType=VPC,VpcConnectorArn=<vpc-connector-arn>}" \
  --health-check-configuration Protocol=HTTP,Path=/healthz
```

Then point CloudFront's `api` origin at the App Runner default domain (`*.awsapprunner.com`, HTTPS) instead of `$ORIGIN_DOMAIN` and drop the ALB. App Runner images must be `linux/amd64`. App Runner has no security-group ingress control, so keep the `X-Origin-Verify` header and enforce it with AWS WAF on the App Runner service. `TRANCHE_TRUSTED_PROXY_HOPS=2` assumes App Runner's front end appends exactly one `X-Forwarded-For` entry after CloudFront's, as the ALB does. Check this once: make a failed sign-in and look at the `ip` of that request in the logs. It should be your own address, not an AWS address. The CloudFront WAF rule in §10 applies unchanged.

## 13. Teardown

Reverse order; RDS deletion protection must be lifted first. This deletes data — snapshot first if you need it.

```bash
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
for td in $(aws ecs list-task-definitions --family-prefix $APP-api --query taskDefinitionArns --output text); do
  aws ecs deregister-task-definition --task-definition $td >/dev/null; done
aws ecs delete-cluster --cluster $APP

# CloudFront: disable, wait, delete.
CFG_ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig > /tmp/cfcfg.json
jq '.Enabled=false' /tmp/cfcfg.json > /tmp/cfcfg-off.json
aws cloudfront update-distribution --id $DIST_ID --if-match $CFG_ETAG --distribution-config file:///tmp/cfcfg-off.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa-rewrite --if-match $(aws cloudfront describe-function --name $APP-spa-rewrite --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC --if-match $(aws cloudfront get-origin-access-control --id $OAC --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $RHP_ID --if-match $(aws cloudfront get-response-headers-policy --id $RHP_ID --query ETag --output text)
aws wafv2 delete-web-acl --region us-east-1 --scope CLOUDFRONT --name $APP-edge --id $WAF_ID \
  --lock-token $(aws wafv2 get-web-acl --region us-east-1 --scope CLOUDFRONT --name $APP-edge --id $WAF_ID --query LockToken --output text)
aws s3 rb s3://$WEB_BUCKET --force

aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN

aws rds modify-db-instance --db-instance-identifier $APP-db --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP-db --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP-db
aws rds delete-db-subnet-group --db-subnet-group-name $APP

aws secretsmanager delete-secret --secret-id $APP/database-url --recovery-window-in-days 7
aws secretsmanager delete-secret --secret-id $APP/admin-password-hash --recovery-window-in-days 7
aws ecr delete-repository --repository-name $APP-api --force
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws iam delete-role-policy --role-name $APP-exec --policy-name read-secrets
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-exec
aws iam delete-role-policy --role-name $APP-task --policy-name ecs-exec
aws iam delete-role --role-name $APP-task
aws acm delete-certificate --certificate-arn $ALB_CERT
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT
# Remove the Route 53 records for $DOMAIN, $ORIGIN_DOMAIN and the ACM validation CNAMEs (Action=DELETE, same bodies).

aws ec2 delete-nat-gateway --nat-gateway-id $NAT
aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $DB_SG $API_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC_ID
```

(Security groups are deleted in dependency order: `DB_SG` references `API_SG`, which references `ALB_SG`. `DB_SG` can only go once the RDS network interfaces are released.)

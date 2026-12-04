# Deploying Plumbline on AWS

Target architecture (one region, two availability zones):

```
viewer ──HTTPS──> CloudFront (exam.example.com, ACM cert in us-east-1, response-headers policy)
                    ├── default  (*)      -> S3 bucket (private, Origin Access Control): built web app
                    └── /api/*            -> ALB (HTTPS, origin.exam.example.com, secret origin header)
                                              └── ECS Fargate service "plumbline-api" (private subnets, port 8080)
                                                    └── RDS PostgreSQL 16 (private subnets, encrypted, TLS)
Secrets Manager: DATABASE_URL, admin password   ·   CloudWatch Logs: /ecs/plumbline-api   ·   ECR: plumbline-api
```

Everything below is plain AWS CLI v2 (bash). Run it top to bottom; each step stores the IDs it creates in shell
variables used later. Replace the values in **0. Variables**. Costs: NAT gateway, ALB, RDS and Fargate bill hourly;
tear down with section 14 when you are done.

## 0. Variables and prerequisites

Requires AWS CLI v2, Docker with buildx, Node 22, `jq`, and a Route 53 hosted zone for your domain.

```bash
export AWS_REGION=eu-west-1
export AWS_PAGER=""
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=plumbline
export DOMAIN=exam.example.com                 # what users open
export ORIGIN_DOMAIN=origin.exam.example.com   # ALB hostname used only by CloudFront
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ    # Route 53 zone that contains both names
export AZ1=${AWS_REGION}a AZ2=${AWS_REGION}b
export ORIGIN_SECRET=$(openssl rand -hex 24)  # CloudFront -> ALB shared header; ALB rejects requests without it
```

## 1. Network: VPC, subnets, gateways, routes

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames '{"Value":true}'

PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.0.0/24 --availability-zone $AZ1 \
  --tag-specifications "ResourceType=subnet,Tags=[{Key=Name,Value=$APP-public-a}]" --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.1.0/24 --availability-zone $AZ2 \
  --tag-specifications "ResourceType=subnet,Tags=[{Key=Name,Value=$APP-public-b}]" --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.10.0/24 --availability-zone $AZ1 \
  --tag-specifications "ResourceType=subnet,Tags=[{Key=Name,Value=$APP-private-a}]" --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.11.0/24 --availability-zone $AZ2 \
  --tag-specifications "ResourceType=subnet,Tags=[{Key=Name,Value=$APP-private-b}]" --query Subnet.SubnetId --output text)

IGW_ID=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --internet-gateway-id $IGW_ID --vpc-id $VPC_ID
PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW_ID
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

# One NAT gateway (tasks pull images from ECR and read Secrets Manager). Use one per AZ for production HA.
EIP_ALLOC=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT_ID=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP_ALLOC --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT_ID
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT_ID
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2
```

## 2. Security groups

The ALB accepts HTTPS only from CloudFront's origin-facing ranges; tasks only from the ALB; the database only from tasks.

```bash
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)

ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "ALB from CloudFront" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"

API_SG=$(aws ec2 create-security-group --group-name $APP-api --description "API tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $API_SG --protocol tcp --port 8080 --source-group $ALB_SG

DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "Postgres from API" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $API_SG
```

## 3. Secrets Manager

```bash
DB_PASSWORD=$(aws secretsmanager get-random-password --exclude-punctuation --password-length 32 --query RandomPassword --output text)
ADMIN_PASSWORD=$(aws secretsmanager get-random-password --exclude-punctuation --password-length 24 --query RandomPassword --output text)
echo "Admin password (store it in your password manager): $ADMIN_PASSWORD"

ADMIN_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/admin-password \
  --secret-string "$ADMIN_PASSWORD" --query ARN --output text)
# DATABASE_URL is created after RDS exists (needs the endpoint), see step 4.
```

## 4. RDS PostgreSQL 16

```bash
PG_VERSION=$(aws rds describe-db-engine-versions --engine postgres \
  --query "DBEngineVersions[?starts_with(EngineVersion,'16.')].EngineVersion | [-1]" --output text)

aws rds create-db-subnet-group --db-subnet-group-name $APP-db \
  --db-subnet-group-description "Plumbline private subnets" --subnet-ids $PRIV1 $PRIV2

aws rds create-db-instance --db-instance-identifier $APP-db \
  --engine postgres --engine-version $PG_VERSION --db-instance-class db.t4g.small \
  --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --db-name plumbline --master-username plumbline --master-user-password "$DB_PASSWORD" \
  --db-subnet-group-name $APP-db --vpc-security-group-ids $DB_SG --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP-db

DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP-db --query 'DBInstances[0].Endpoint.Address' --output text)
# RDS for PostgreSQL 16 enforces TLS (rds.force_ssl=1); the API uses rustls with sslmode=require.
DBURL_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://plumbline:${DB_PASSWORD}@${DB_HOST}:5432/plumbline?sslmode=require" --query ARN --output text)
```

## 5. ECR and the API image

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --encryption-configuration encryptionType=AES256
export IMAGE=$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$(git rev-parse --short HEAD 2>/dev/null || date +%Y%m%d%H%M)

aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
docker buildx build --platform linux/amd64 -t $IMAGE --push ./api
```

The build is offline-checked (`SQLX_OFFLINE=true`, committed `api/.sqlx`), so no database is needed to build.

## 6. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{ "Version": "2012-10-17",
  "Statement": [{ "Effect": "Allow", "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }] }
JSON

# Execution role: pull from ECR, write logs, read exactly the two secrets.
aws iam create-role --role-name $APP-ecs-execution --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-ecs-execution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
cat > /tmp/secrets-read.json <<JSON
{ "Version": "2012-10-17",
  "Statement": [{ "Effect": "Allow", "Action": "secretsmanager:GetSecretValue",
                  "Resource": ["$DBURL_SECRET_ARN", "$ADMIN_SECRET_ARN"] }] }
JSON
aws iam put-role-policy --role-name $APP-ecs-execution --policy-name read-secrets --policy-document file:///tmp/secrets-read.json

# Task role: the API calls no AWS APIs, so it gets no permissions.
aws iam create-role --role-name $APP-ecs-task --assume-role-policy-document file:///tmp/ecs-trust.json
EXEC_ROLE_ARN=$(aws iam get-role --role-name $APP-ecs-execution --query Role.Arn --output text)
TASK_ROLE_ARN=$(aws iam get-role --role-name $APP-ecs-task --query Role.Arn --output text)
```

## 7. TLS certificates (ACM)

```bash
# (a) ALB origin certificate, in the deployment region.
ORIGIN_CERT_ARN=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN --validation-method DNS --query CertificateArn --output text)
# (b) CloudFront viewer certificate, must be in us-east-1.
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
sleep 15

for pair in "$AWS_REGION $ORIGIN_CERT_ARN" "us-east-1 $CF_CERT_ARN"; do
  set -- $pair
  REC=$(aws acm describe-certificate --region $1 --certificate-arn $2 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord' --output json)
  aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
    \"ResourceRecordSet\":{\"Name\":$(echo $REC | jq .Name),\"Type\":\"CNAME\",\"TTL\":300,
    \"ResourceRecords\":[{\"Value\":$(echo $REC | jq .Value)}]}}]}"
done
aws acm wait certificate-validated --certificate-arn $ORIGIN_CERT_ARN
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
```

## 8. Application Load Balancer and target group

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true Key=idle_timeout.timeout_seconds,Value=60

TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID --target-type ip \
  --health-check-protocol HTTP --health-check-path /api/health --matcher HttpCode=200 \
  --health-check-interval-seconds 15 --healthy-threshold-count 2 --unhealthy-threshold-count 3 \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN --attributes Key=deregistration_delay.timeout_seconds,Value=30

# HTTPS listener: default 403; forward only requests carrying CloudFront's secret header.
LISTENER_ARN=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ORIGIN_CERT_ARN \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER_ARN --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_SECRET]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN

aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"dualstack.$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 9. ECS Fargate: cluster, task definition, service

`PLUMBLINE_TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer address to `X-Forwarded-For` and the ALB appends
CloudFront's address, so the client is the second address from the right. Set `SEED_DEMO=true` only for a demo.

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<JSON
{
  "family": "$APP-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "512", "memory": "1024",
  "runtimePlatform": { "cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX" },
  "executionRoleArn": "$EXEC_ROLE_ARN",
  "taskRoleArn": "$TASK_ROLE_ARN",
  "containerDefinitions": [{
    "name": "api",
    "image": "$IMAGE",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{ "containerPort": 8080, "protocol": "tcp" }],
    "environment": [
      { "name": "PLUMBLINE_BIND", "value": "0.0.0.0:8080" },
      { "name": "PLUMBLINE_PUBLIC_ORIGIN", "value": "https://$DOMAIN" },
      { "name": "PLUMBLINE_COOKIE_SECURE", "value": "true" },
      { "name": "PLUMBLINE_TRUSTED_PROXY_HOPS", "value": "2" },
      { "name": "PLUMBLINE_DB_MAX_CONNECTIONS", "value": "20" },
      { "name": "PLUMBLINE_ADMIN_EMAIL", "value": "admin@$DOMAIN" },
      { "name": "SEED_DEMO", "value": "false" },
      { "name": "RUST_LOG", "value": "info,tower_http=info,sqlx=warn" }
    ],
    "secrets": [
      { "name": "DATABASE_URL", "valueFrom": "$DBURL_SECRET_ARN" },
      { "name": "PLUMBLINE_ADMIN_PASSWORD", "valueFrom": "$ADMIN_SECRET_ARN" }
    ],
    "healthCheck": { "command": ["CMD", "/app/plumbline-api", "healthcheck"], "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 30 },
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api" } }
  }]
}
JSON
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query taskDefinition.taskDefinitionArn --output text)

# One task: rate limits and the results single-flight lock are in-process (ADR). Scale vertically first.
aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF_ARN \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$API_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60 \
  --deployment-configuration "maximumPercent=200,minimumHealthyPercent=100,deploymentCircuitBreaker={enable=true,rollback=true}"
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run automatically at start-up (embedded sqlx migrations); the admin user is created from the secret if missing.

## 10. S3 bucket for the web build

```bash
WEB_BUCKET=$APP-web-$ACCOUNT_ID-$AWS_REGION
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $WEB_BUCKET \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'
aws s3api put-bucket-ownership-controls --bucket $WEB_BUCKET --ownership-controls 'Rules=[{ObjectOwnership=BucketOwnerEnforced}]'
```
(In `us-east-1` omit `--create-bucket-configuration`.)

## 11. CloudFront: OAC, response-headers policy, distribution

The response-headers policy applies the same security headers as `web/nginx.conf` to every response (web and API).
The CSP hash allows only the inline theme script in `index.html`. If that script changes, recompute with
`python3 -c "import re,hashlib,base64;s=re.search(r'<script>(.*?)</script>',open('web/dist/index.html').read(),re.S).group(1);print(base64.b64encode(hashlib.sha256(s.encode()).digest()).decode())"`
and update both this policy and `web/nginx.conf` ("CSP hash").

```bash
OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-web,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

cat > /tmp/headers-policy.json <<'JSON'
{
  "Name": "plumbline-security-headers",
  "Comment": "CSP, nosniff, referrer, frame-ancestors none, HSTS",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": { "Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self' 'sha256-tXVFpZhAa3/u4fsQMV9uvL9PFikpx2YRxgmIq7EQtVY='; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'" },
    "ContentTypeOptions": { "Override": true },
    "FrameOptions": { "Override": true, "FrameOption": "DENY" },
    "ReferrerPolicy": { "Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin" },
    "StrictTransportSecurity": { "Override": true, "AccessControlMaxAgeSec": 63072000, "IncludeSubdomains": true, "Preload": false },
    "XSSProtection": { "Override": true, "Protection": false }
  },
  "CustomHeadersConfig": { "Quantity": 2, "Items": [
    { "Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true },
    { "Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true } ] }
}
JSON
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers-policy.json \
  --query ResponseHeadersPolicy.Id --output text)

# SPA routing for the web behavior only (see the note below).
cat > /tmp/spa.js <<'JS'
function handler(event) {
  var request = event.request;
  if (request.uri.indexOf('.') === -1) { request.uri = '/index.html'; }
  return request;
}
JS
aws cloudfront create-function --name $APP-spa --function-config Comment="SPA routes",Runtime=cloudfront-js-2.0 \
  --function-code fileb:///tmp/spa.js
aws cloudfront publish-function --name $APP-spa \
  --if-match $(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
SPA_FN_ARN=$(aws cloudfront describe-function --name $APP-spa --stage LIVE --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

# Managed policies: CachingOptimized (web), CachingDisabled (API), AllViewerExceptHostHeader (forwards
# cookies, query strings and the Origin header the API's CSRF check needs).
CACHE_OPTIMIZED=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_DISABLED=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ORP_ALL_EXCEPT_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/distribution.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "Plumbline",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "Aliases": { "Quantity": 1, "Items": ["$DOMAIN"] },
  "ViewerCertificate": { "ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021" },
  "DefaultRootObject": "index.html",
  "Origins": { "Quantity": 2, "Items": [
    { "Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
      "S3OriginConfig": { "OriginAccessIdentity": "" } },
    { "Id": "api", "DomainName": "$ORIGIN_DOMAIN",
      "CustomHeaders": { "Quantity": 1, "Items": [ { "HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_SECRET" } ] },
      "CustomOriginConfig": { "HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
        "OriginSslProtocols": { "Quantity": 1, "Items": ["TLSv1.2"] }, "OriginReadTimeout": 60, "OriginKeepaliveTimeout": 5 } } ] },
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "AllowedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"], "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] } },
    "CachePolicyId": "$CACHE_OPTIMIZED", "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "FunctionAssociations": { "Quantity": 1, "Items": [ { "FunctionARN": "$SPA_FN_ARN", "EventType": "viewer-request" } ] } },
  "CacheBehaviors": { "Quantity": 1, "Items": [ {
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
    "AllowedMethods": { "Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
                        "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] } },
    "CachePolicyId": "$CACHE_DISABLED", "OriginRequestPolicyId": "$ORP_ALL_EXCEPT_HOST",
    "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID" } ] }
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/distribution.json --query Distribution.Id --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Allow only this distribution to read the bucket.
cat > /tmp/bucket-policy.json <<JSON
{ "Version": "2012-10-17",
  "Statement": [{ "Sid": "CloudFrontRead", "Effect": "Allow",
    "Principal": { "Service": "cloudfront.amazonaws.com" }, "Action": "s3:GetObject",
    "Resource": "arn:aws:s3:::$WEB_BUCKET/*",
    "Condition": { "StringEquals": { "AWS:SourceArn": "arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID" } } }] }
JSON
aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy file:///tmp/bucket-policy.json

# exam.example.com -> CloudFront (Z2FDTNDATAQYW2 is CloudFront's fixed alias zone id).
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
```

The SPA function rewrites extension-less paths on the **default (S3) behavior only** to `/index.html`, so client-side
routes (`/take`, `/results`, ...) load, while `/api/*` responses (including `application/problem+json` 4xx bodies the
UI switches on) pass through untouched. Do not use distribution-wide custom error responses for SPA routing: they
would also rewrite API 403/404 errors.

## 12. Build and publish the web app

```bash
(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$WEB_BUCKET/ --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths "/index.html"
```

## 13. Verify, then redeploy on change

```bash
curl -fsS https://$DOMAIN/api/health                      # {"status":"ok"}
curl -sI https://$DOMAIN/ | grep -iE 'content-security|x-content-type|referrer|strict-transport'
curl -s -o /dev/null -w '%{http_code}\n' https://$ORIGIN_DOMAIN/api/health   # 403: ALB rejects direct access
```
Sign in at `https://$DOMAIN` as `admin@$DOMAIN` with the password from step 3.

New API version: rebuild and push `$IMAGE` (step 5, new tag), edit `image` in `/tmp/taskdef.json`, register it, then
`aws ecs update-service --cluster $APP --service $APP-api --task-definition <new-arn> && aws ecs wait services-stable --cluster $APP --services $APP-api`.
New web version: step 12.

## 14. Teardown (reverse order)

```bash
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
aws ecs deregister-task-definition --task-definition $TASKDEF_ARN
aws ecs delete-cluster --cluster $APP
aws logs delete-log-group --log-group-name /ecs/$APP-api

# CloudFront: disable, wait, delete (needs the current ETag each time)
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig \
  | jq '.Enabled=false' > /tmp/dist-disabled.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dist-disabled.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_POLICY_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa \
  --if-match $(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws s3 rm s3://$WEB_BUCKET --recursive && aws s3api delete-bucket --bucket $WEB_BUCKET

aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN

aws rds modify-db-instance --db-instance-identifier $APP-db --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP-db --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP-db
aws rds delete-db-subnet-group --db-subnet-group-name $APP-db

aws secretsmanager delete-secret --secret-id $DBURL_SECRET_ARN --force-delete-without-recovery
aws secretsmanager delete-secret --secret-id $ADMIN_SECRET_ARN --force-delete-without-recovery
aws ecr delete-repository --repository-name $APP-api --force
aws acm delete-certificate --certificate-arn $ORIGIN_CERT_ARN
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN   # after the distribution is gone

aws iam delete-role-policy --role-name $APP-ecs-execution --policy-name read-secrets
aws iam detach-role-policy --role-name $APP-ecs-execution --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-ecs-execution
aws iam delete-role --role-name $APP-ecs-task

aws ec2 delete-nat-gateway --nat-gateway-id $NAT_ID
aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT_ID
aws ec2 release-address --allocation-id $EIP_ALLOC
for sg in $DB_SG $API_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW_ID --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW_ID
aws ec2 delete-vpc --vpc-id $VPC_ID
# Finally remove the Route 53 records for $DOMAIN, $ORIGIN_DOMAIN and the two ACM validation CNAMEs.
```

# Deploying Cairn on AWS

Target layout (one district, one API task, ADR §1):

```
viewer ──HTTPS──> CloudFront (cairn.example.org, response-headers policy)
                   ├─ default (*)   ──OAC──> S3 bucket (web/dist, private)
                   └─ /api/*        ──HTTPS + secret header──> ALB (api-origin.example.org)
                                                                └─> ECS Fargate service (1 task, image in ECR)
                                                                     └─> RDS PostgreSQL 16 (private subnets)
                                                                          DATABASE_URL in Secrets Manager
```

The browser only ever talks to `https://cairn.example.org`. `/api/*` is same-origin, so the session cookie
(`HttpOnly; SameSite=Lax; Secure`) and the API's CSRF Origin check work without CORS.

All commands are AWS CLI v2 in bash. Replace the values in the first block. Commands that print an ID store it
in a variable for the next step; run them in one shell session (or write the variables down).

## 0. Variables

```bash
export AWS_REGION=us-east-2
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=cairn
export WEB_DOMAIN=cairn.example.org          # what teachers type
export ORIGIN_DOMAIN=api-origin.example.org   # ALB name CloudFront connects to (not used by browsers)
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ   # Route 53 zone for example.org (or create DNS records elsewhere)
export ORIGIN_SECRET=$(openssl rand -hex 32)  # CloudFront -> ALB shared header value
export IMAGE_TAG=$(git rev-parse --short HEAD 2>/dev/null || date +%Y%m%d%H%M)
```

## 1. Network: VPC, subnets, security groups

Two public subnets (ALB, Fargate tasks with a public IP for ECR/Secrets Manager/Logs egress, no NAT gateway cost)
and two private subnets (RDS, no internet route). Ingress to tasks is only from the ALB security group.

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames
AZ1=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[0].ZoneName' --output text)
AZ2=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[1].ZoneName' --output text)

PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW_ID=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --vpc-id $VPC_ID --internet-gateway-id $IGW_ID
RT_PUB=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $RT_PUB --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW_ID
aws ec2 associate-route-table --route-table-id $RT_PUB --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $RT_PUB --subnet-id $PUB2
# Private subnets keep the VPC main route table (local only).

# ALB: HTTPS only from CloudFront's origin-facing IP ranges (AWS managed prefix list).
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
SG_ALB=$(aws ec2 create-security-group --vpc-id $VPC_ID --group-name $APP-alb \
  --description "ALB from CloudFront" --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_ALB \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"

SG_API=$(aws ec2 create-security-group --vpc-id $VPC_ID --group-name $APP-api \
  --description "API tasks from ALB" --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_API --protocol tcp --port 8080 --source-group $SG_ALB

SG_DB=$(aws ec2 create-security-group --vpc-id $VPC_ID --group-name $APP-db \
  --description "Postgres from API" --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_DB --protocol tcp --port 5432 --source-group $SG_API
```

## 2. RDS PostgreSQL 16 and the DATABASE_URL secret

```bash
aws rds create-db-subnet-group --db-subnet-group-name $APP-db \
  --db-subnet-group-description "Cairn private subnets" --subnet-ids $PRIV1 $PRIV2

# Alphanumeric only, so it needs no URL escaping inside DATABASE_URL.
DB_PASSWORD=$(aws secretsmanager get-random-password --password-length 32 --exclude-punctuation \
  --query RandomPassword --output text)

aws rds create-db-instance \
  --db-instance-identifier $APP-db \
  --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.small --allocated-storage 20 --storage-type gp3 \
  --master-username cairn --master-user-password "$DB_PASSWORD" --db-name cairn \
  --db-subnet-group-name $APP-db --vpc-security-group-ids $SG_DB \
  --no-publicly-accessible --storage-encrypted \
  --backup-retention-period 7 --deletion-protection \
  --auto-minor-version-upgrade --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP-db
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP-db \
  --query 'DBInstances[0].Endpoint.Address' --output text)

# RDS for PostgreSQL 16 enforces TLS (rds.force_ssl=1); sslmode=require encrypts the connection.
SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://cairn:${DB_PASSWORD}@${DB_HOST}:5432/cairn?sslmode=require" \
  --query ARN --output text)
unset DB_PASSWORD
```

## 3. ECR and the API image

```bash
aws ecr create-repository --repository-name $APP-api \
  --image-scanning-configuration scanOnPush=true --image-tag-mutability IMMUTABLE
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com

# api/Dockerfile builds with SQLX_OFFLINE=true from the committed api/.sqlx (no database needed).
docker build --platform linux/amd64 -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG ./api
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG
```

## 4. ACM certificates

CloudFront needs its certificate in `us-east-1`; the ALB needs one in `$AWS_REGION`.

```bash
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $WEB_DOMAIN \
  --validation-method DNS --query CertificateArn --output text)
ALB_CERT_ARN=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN \
  --validation-method DNS --query CertificateArn --output text)

# Create the DNS validation CNAMEs (Route 53 shown; any DNS works).
for pair in "us-east-1 $CF_CERT_ARN" "$AWS_REGION $ALB_CERT_ARN"; do
  set -- $pair
  read NAME VALUE < <(aws acm describe-certificate --region $1 --certificate-arn $2 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord.[Name,Value]' --output text)
  aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch \
    "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$NAME\",\"Type\":\"CNAME\",\"TTL\":300,\"ResourceRecords\":[{\"Value\":\"$VALUE\"}]}}]}"
done
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
aws acm wait certificate-validated --certificate-arn $ALB_CERT_ARN
```

## 5. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
# Execution role: pull from ECR, write logs, read exactly one secret.
aws iam create-role --role-name $APP-task-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-task-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name $APP-task-exec --policy-name read-database-url --policy-document \
  "{\"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",\"Resource\":\"$SECRET_ARN\"}]}"
# Task role: the API calls no AWS APIs, so it gets no permissions.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
```

## 6. ALB, target group (health check /healthz), listener

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $SG_ALB --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true

TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-protocol HTTP --health-check-path /healthz \
  --health-check-interval-seconds 15 --healthy-threshold-count 2 --unhealthy-threshold-count 3 \
  --matcher HttpCode=200 --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN \
  --attributes Key=deregistration_delay.timeout_seconds,Value=15

# Default action rejects; only requests carrying CloudFront's secret header reach the API.
LISTENER_ARN=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT_ARN \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER_ARN --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_SECRET]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN

aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch \
  "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 7. ECS Fargate: cluster, task definition, service

`CAIRN_TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer IP to `X-Forwarded-For`, the ALB appends CloudFront's,
so the login rate limiter takes the 2nd entry from the right (anything a client prepends is ignored).
Keep `desiredCount` at 1: the login rate limiter is in-process (ADR §2), and one task handles the target scale.

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<JSON
{
  "family": "$APP-api",
  "requiresCompatibilities": ["FARGATE"],
  "networkMode": "awsvpc",
  "cpu": "1024",
  "memory": "2048",
  "runtimePlatform": {"cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX"},
  "executionRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task",
  "containerDefinitions": [{
    "name": "api",
    "image": "$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "CAIRN_BIND", "value": "0.0.0.0:8080"},
      {"name": "CAIRN_ALLOWED_ORIGINS", "value": "https://$WEB_DOMAIN"},
      {"name": "CAIRN_COOKIE_SECURE", "value": "true"},
      {"name": "CAIRN_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "CAIRN_SEED", "value": "0"},
      {"name": "RUST_LOG", "value": "info"}
    ],
    "secrets": [{"name": "DATABASE_URL", "valueFrom": "$SECRET_ARN"}],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/cairn", "healthcheck"], "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 60},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
JSON
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json \
  --query taskDefinition.taskDefinitionArn --output text)

aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF_ARN \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --deployment-configuration "maximumPercent=200,minimumHealthyPercent=100,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PUB1,$PUB2],securityGroups=[$SG_API],assignPublicIp=ENABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run on every start (embedded `sqlx` migrator); a demo install can set `CAIRN_SEED=1` once
(demo users `teacher@cairn.test` / `admin@cairn.test`, password `cairn-demo-2026`). Never seed a real district.

## 8. S3 bucket for the web app

```bash
WEB_BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $WEB_BUCKET --server-side-encryption-configuration \
  '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'
aws s3api put-bucket-ownership-controls --bucket $WEB_BUCKET \
  --ownership-controls 'Rules=[{ObjectOwnership=BucketOwnerEnforced}]'

(cd web && npm ci && npm run build)   # produces web/dist; the app calls the API at relative /api
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude index.html \
  --cache-control "public, max-age=31536000, immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"
```

## 9. CloudFront: response-headers policy, SPA rewrite, distribution

The response-headers policy mirrors `web/nginx.conf` and adds HSTS. It is attached to both behaviors.

```bash
cat > /tmp/headers.json <<'JSON'
{
  "Name": "cairn-security-headers",
  "Comment": "CSP, HSTS, nosniff, frame-ancestors, referrer policy",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "same-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 63072000, "IncludeSubdomains": true, "Preload": false}
  },
  "CustomHeadersConfig": {"Quantity": 2, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true},
    {"Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true}
  ]},
  "ServerTimingHeadersConfig": {"Enabled": false}
}
JSON
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy \
  --response-headers-policy-config file:///tmp/headers.json --query ResponseHeadersPolicy.Id --output text)

# SPA routes (/students/...) -> /index.html on the S3 behavior only, so API 404s stay JSON.
cat > /tmp/spa.js <<'JS'
function handler(event) {
  var req = event.request;
  if (req.uri.indexOf('.') === -1) { req.uri = '/index.html'; }
  return req;
}
JS
aws cloudfront create-function --name $APP-spa-rewrite --function-code fileb:///tmp/spa.js \
  --function-config Comment="SPA fallback",Runtime=cloudfront-js-2.0
SPA_ETAG=$(aws cloudfront describe-function --name $APP-spa-rewrite --query ETag --output text)
aws cloudfront publish-function --name $APP-spa-rewrite --if-match $SPA_ETAG
SPA_FN_ARN=$(aws cloudfront describe-function --name $APP-spa-rewrite --stage LIVE \
  --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-web-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

# Managed policies: CachingOptimized, CachingDisabled, AllViewerExceptHostHeader (forwards Cookie, Origin, query).
CACHE_OPTIMIZED=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_DISABLED=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ORP_ALL_VIEWER_EXCEPT_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/dist.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "Cairn",
  "Enabled": true,
  "Aliases": {"Quantity": 1, "Items": ["$WEB_DOMAIN"]},
  "DefaultRootObject": "index.html",
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 30, "OriginKeepaliveTimeout": 5},
     "CustomHeaders": {"Quantity": 1, "Items": [{"HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_SECRET"}]}}
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"], "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
    "CachePolicyId": "$CACHE_OPTIMIZED", "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "FunctionAssociations": {"Quantity": 1, "Items": [{"FunctionARN": "$SPA_FN_ARN", "EventType": "viewer-request"}]}
  },
  "CacheBehaviors": {"Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
    "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
                       "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
    "CachePolicyId": "$CACHE_DISABLED", "OriginRequestPolicyId": "$ORP_ALL_VIEWER_EXCEPT_HOST",
    "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID"
  }]}
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/dist.json --query Distribution.Id --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [{\"Effect\": \"Allow\", \"Principal\": {\"Service\": \"cloudfront.amazonaws.com\"},
    \"Action\": \"s3:GetObject\", \"Resource\": \"arn:aws:s3:::$WEB_BUCKET/*\",
    \"Condition\": {\"StringEquals\": {\"AWS:SourceArn\": \"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID\"}}}]}"

# DNS for the site (CloudFront's hosted zone id is always Z2FDTNDATAQYW2).
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch \
  "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$WEB_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
```

Check: `curl -sI https://$WEB_DOMAIN/ | grep -i content-security-policy` and
`curl -s https://$WEB_DOMAIN/api/v1/auth/me` (expect a 401 `application/problem+json`).
A direct request to `https://$ORIGIN_DOMAIN/api/v1/auth/me` without the secret header gets 403 from the ALB.

## 10. Updates

```bash
# API: build + push a new tag (step 3), register a task definition revision with it, roll the service.
OLD_TAG=$IMAGE_TAG; IMAGE_TAG=$(git rev-parse --short HEAD)   # then docker build/push as in step 3
sed -i "s#:$OLD_TAG\"#:$IMAGE_TAG\"#" /tmp/taskdef.json
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query taskDefinition.taskDefinitionArn --output text)
aws ecs update-service --cluster $APP --service $APP-api --task-definition $TASKDEF_ARN
# Web: sync the new dist (as in step 8), then invalidate the HTML entry point.
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

## 11. Security notes

- Secrets: only `DATABASE_URL` is secret; it lives in Secrets Manager and is injected by the execution role.
  `ORIGIN_SECRET` is stored only in the CloudFront origin config and the ALB rule; rotate it by updating both.
- The API checks `Origin` against `CAIRN_ALLOWED_ORIGINS` on every POST/PUT; `AllViewerExceptHostHeader`
  forwards the browser's `Origin` and `Cookie` headers to the ALB.
- Passwords are argon2id (m=19456 KiB, t=2, p=1); sessions are server-side (SHA-256 of the token stored).
- RDS is private, encrypted, TLS-only, with 7-day backups and deletion protection.

## 12. Teardown

Reverse order. Disabling a CloudFront distribution takes several minutes before it can be deleted.

```bash
# CloudFront
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig > /tmp/dist-off.json
sed -i 's/"Enabled": true/"Enabled": false/' /tmp/dist-off.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dist-off.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID \
  --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa-rewrite \
  --if-match $(aws cloudfront describe-function --name $APP-spa-rewrite --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_POLICY_ID --query ETag --output text)

# Web bucket
aws s3 rm s3://$WEB_BUCKET --recursive
aws s3api delete-bucket --bucket $WEB_BUCKET

# ECS + ALB
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
for td in $(aws ecs list-task-definitions --family-prefix $APP-api --query taskDefinitionArns --output text); do
  aws ecs deregister-task-definition --task-definition $td > /dev/null; done
aws ecs delete-cluster --cluster $APP
aws elbv2 delete-listener --listener-arn $LISTENER_ARN
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws ecr delete-repository --repository-name $APP-api --force

# RDS (keeps a final snapshot; use --skip-final-snapshot instead to drop the data)
aws rds modify-db-instance --db-instance-identifier $APP-db --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP-db --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP-db
aws rds delete-db-subnet-group --db-subnet-group-name $APP-db
aws secretsmanager delete-secret --secret-id $APP/database-url --recovery-window-in-days 7

# IAM
aws iam delete-role-policy --role-name $APP-task-exec --policy-name read-database-url
aws iam detach-role-policy --role-name $APP-task-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-task-exec
aws iam delete-role --role-name $APP-task

# ACM + DNS (delete the Route 53 records for $WEB_DOMAIN, $ORIGIN_DOMAIN and the validation CNAMEs first)
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN
aws acm delete-certificate --certificate-arn $ALB_CERT_ARN

# Network (security groups after ENIs are gone)
aws ec2 delete-security-group --group-id $SG_DB
aws ec2 delete-security-group --group-id $SG_API
aws ec2 delete-security-group --group-id $SG_ALB
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $RT_PUB
aws ec2 detach-internet-gateway --internet-gateway-id $IGW_ID --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW_ID
aws ec2 delete-vpc --vpc-id $VPC_ID
```

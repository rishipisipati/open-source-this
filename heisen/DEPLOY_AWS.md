# Deploying Heisen on AWS

Target layout (one region, plus us-east-1 for the CloudFront certificate):

```
viewer ──HTTPS──> CloudFront (heisen.example.com, response-headers policy)
                    ├── default  ──> S3 (private, OAC)          web/dist  (SPA)
                    └── /api/*   ──> ALB (HTTPS, origin.heisen.example.com)
                                       └── ECS Fargate service "heisen-api" (private subnets)
                                             └── RDS PostgreSQL 16 (private subnets)
Secrets Manager: DATABASE_URL, admin password      ECR: heisen-api image
```

The browser only ever talks to `https://heisen.example.com`, so the SPA and API are same-origin
(session cookie `SameSite=Lax; Secure; HttpOnly`). Every command below is plain AWS CLI v2; run
them in order from the project root (`heisen/`). Replace the values in the first block.

## 0. Variables

```bash
export AWS_REGION=eu-central-1            # API, RDS, ECS, ALB, S3
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export DOMAIN=heisen.example.com          # what users open
export ORIGIN_DOMAIN=origin.heisen.example.com   # ALB hostname used by CloudFront
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ      # Route 53 zone of example.com
export APP=heisen
export IMAGE_TAG=$(git rev-parse --short HEAD)
```

## 1. Networking (VPC, subnets, NAT, security groups)

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.42.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames
read AZ1 AZ2 <<<$(aws ec2 describe-availability-zones --query 'AvailabilityZones[0:2].ZoneName' --output text)

PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

# NAT so private tasks can reach ECR, Secrets Manager and CloudWatch Logs.
# (Cheaper at scale: interface VPC endpoints for ecr.api, ecr.dkr, secretsmanager, logs + S3 gateway.)
EIP=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2

# Security groups: ALB accepts 443 only from CloudFront; tasks only from the ALB; RDS only from tasks.
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "ALB from CloudFront" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
TASK_SG=$(aws ec2 create-security-group --group-name $APP-task --description "API tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 8080 --source-group $ALB_SG
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "RDS from tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
```

## 2. RDS PostgreSQL 16 and Secrets Manager

```bash
DB_PASSWORD=$(aws secretsmanager get-random-password --password-length 32 --exclude-punctuation --query RandomPassword --output text)
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description $APP \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-instance --db-instance-identifier $APP --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.small --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --master-username heisen --master-user-password "$DB_PASSWORD" --db-name heisen \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection
aws rds wait db-instance-available --db-instance-identifier $APP
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP --query 'DBInstances[0].Endpoint.Address' --output text)

# The API reads one connection string; RDS enforces TLS (sslmode=require).
DB_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://heisen:${DB_PASSWORD}@${DB_HOST}:5432/heisen?sslmode=require" \
  --query ARN --output text)
ADMIN_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/admin-password \
  --secret-string "$(aws secretsmanager get-random-password --password-length 24 --exclude-punctuation --query RandomPassword --output text)" \
  --query ARN --output text)
unset DB_PASSWORD
```

The admin password (minimum 10 characters, enforced on start) is read once to create
`admin@…` if missing: `aws secretsmanager get-secret-value --secret-id $APP/admin-password`.

## 3. ECR image

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --encryption-configuration encryptionType=AES256
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
docker build -f api/Dockerfile -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG .
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG
```

## 4. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name $APP-exec --policy-name read-secrets --policy-document "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",
                  \"Resource\":[\"$DB_SECRET_ARN\",\"$ADMIN_SECRET_ARN\"]}]}"
# The task itself calls no AWS APIs; it gets an empty task role.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
```

## 5. Certificates (ACM) and DNS validation

```bash
# CloudFront certificates must live in us-east-1; the ALB certificate in $AWS_REGION.
CF_CERT=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
ALB_CERT=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN --validation-method DNS --query CertificateArn --output text)
for c in "us-east-1 $CF_CERT" "$AWS_REGION $ALB_CERT"; do set -- $c
  REC=$(aws acm describe-certificate --region $1 --certificate-arn $2 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord' --output json)
  aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
    \"ResourceRecordSet\":{\"Name\":$(echo $REC | jq .Name),\"Type\":\"CNAME\",\"TTL\":300,
    \"ResourceRecords\":[{\"Value\":$(echo $REC | jq .Value)}]}}]}"
  aws acm wait certificate-validated --region $1 --certificate-arn $2
done
```

## 6. ALB

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /api/v1/health --health-check-interval-seconds 15 \
  --healthy-threshold-count 2 --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT \
  --default-actions Type=forward,TargetGroupArn=$TG_ARN
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 7. ECS Fargate: cluster, task definition, service

`TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer IP to `X-Forwarded-For`, the ALB appends
CloudFront's, so the client is the second entry from the right (used by the sign-in rate limit).
`HEISEN_ALLOWED_ORIGINS` must be the public origin: CloudFront forwards the viewer's `Origin`
but not its `Host`, and the API rejects cookie-authenticated mutations from unknown origins.

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<JSON
{
  "family": "$APP-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "512",
  "memory": "1024",
  "runtimePlatform": {"cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX"},
  "executionRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task",
  "containerDefinitions": [{
    "name": "api",
    "image": "$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG",
    "essential": true,
    "readonlyRootFilesystem": true,
    "user": "65532:65532",
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "HEISEN_BIND", "value": "0.0.0.0:8080"},
      {"name": "TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "HEISEN_ALLOWED_ORIGINS", "value": "https://$DOMAIN"},
      {"name": "HEISEN_ADMIN_EMAIL", "value": "admin@$DOMAIN"},
      {"name": "HEISEN_SEED", "value": "0"},
      {"name": "RUST_LOG", "value": "info,sqlx=warn"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_SECRET_ARN"},
      {"name": "HEISEN_ADMIN_PASSWORD", "valueFrom": "$ADMIN_SECRET_ARN"}
    ],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/heisen", "healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 60},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
JSON
TASKDEF=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query taskDefinition.taskDefinitionArn --output text)

aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF \
  --desired-count 1 --launch-type FARGATE --health-check-grace-period-seconds 90 \
  --deployment-configuration "minimumHealthyPercent=100,maximumPercent=200,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$TASK_SG],assignPublicIp=DISABLED}" \
  --load-balancers targetGroupArn=$TG_ARN,containerName=api,containerPort=8080
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run on start (embedded, idempotent). For a demo instance set `HEISEN_SEED=1`.
One task is the intended size (stats are recomputed per ingest under a Postgres advisory
lock, so more tasks are safe; the sign-in rate limit is per task).

## 8. Web: S3 + CloudFront with a response-headers policy

```bash
(cd web && npm ci && npm run build)
WEB_BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $WEB_BUCKET --server-side-encryption-configuration \
  '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'
aws s3 sync web/dist s3://$WEB_BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"
```

Security headers (the same set nginx sends in docker compose). The CSP allows exactly the
inline scripts of the built `index.html` by hash, so recompute it on every web deploy:

```bash
SCRIPT_HASHES=$(node -e '
  const h=require("fs").readFileSync("web/dist/index.html","utf8"),c=require("crypto"),o=[];
  for (const m of h.matchAll(/<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/g))
    if (m[1].trim()) o.push("'"'"'sha256-"+c.createHash("sha256").update(m[1]).digest("base64")+"'"'"'");
  process.stdout.write(o.join(" "))')
cat > /tmp/headers.json <<JSON
{
  "Name": "$APP-security-headers",
  "Comment": "Heisen security headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self' $SCRIPT_HASHES; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 63072000, "IncludeSubdomains": true, "Preload": true},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "no-referrer"}
  },
  "CustomHeadersConfig": {"Quantity": 2, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true},
    {"Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true}
  ]},
  "ServerTimingHeadersConfig": {"Enabled": false}
}
JSON
HEADERS_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers.json \
  --query ResponseHeadersPolicy.Id --output text)
# On later deploys: aws cloudfront get-response-headers-policy-config --id $HEADERS_ID (for the ETag),
# then update-response-headers-policy --id $HEADERS_ID --if-match <ETag> with the new hashes.

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-web,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

# SPA fallback without touching /api errors: rewrite extension-less paths to /index.html.
cat > /tmp/spa.js <<'JS'
function handler(event) {
  var r = event.request;
  if (!r.uri.startsWith('/api/') && r.uri.indexOf('.') === -1) { r.uri = '/index.html'; }
  return r;
}
JS
aws cloudfront create-function --name $APP-spa --function-code fileb:///tmp/spa.js \
  --function-config Comment="SPA fallback",Runtime=cloudfront-js-2.0
SPA_ETAG=$(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront publish-function --name $APP-spa --if-match $SPA_ETAG
SPA_ARN=$(aws cloudfront describe-function --name $APP-spa --stage LIVE --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

# Managed policies: CachingOptimized, CachingDisabled, AllViewerExceptHostHeader.
CACHE_OPT=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_OFF=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ALL_VIEWER_NO_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac
cat > /tmp/dist.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "DefaultRootObject": "index.html",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "Comment": "Heisen",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60}}
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$HEADERS_ID",
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]},
    "FunctionAssociations": {"Quantity": 1, "Items": [{"EventType": "viewer-request", "FunctionARN": "$SPA_ARN"}]}
  },
  "CacheBehaviors": {"Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
    "CachePolicyId": "$CACHE_OFF", "OriginRequestPolicyId": "$ALL_VIEWER_NO_HOST", "ResponseHeadersPolicyId": "$HEADERS_ID",
    "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
                       "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}}
  }]}
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/dist.json --query Distribution.Id --output text)
DIST_DNS=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},
    \"Action\":\"s3:GetObject\",\"Resource\":\"arn:aws:s3:::$WEB_BUCKET/*\",
    \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID\"}}}]}"

# Z2FDTNDATAQYW2 is CloudFront's fixed alias hosted zone id.
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DNS\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
curl -fsS https://$DOMAIN/api/v1/health
```

CI uploads then use `https://$DOMAIN/api/v1/projects/<slug>/runs` with a token created in the UI
(Runs → setup). Uploads are at most 10 MB, within CloudFront's request body limit.

## 9. Deploying a new version

```bash
docker build -f api/Dockerfile -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG . && \
  docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG
sed -i "s|$APP-api:[^\"]*\"|$APP-api:$IMAGE_TAG\"|" /tmp/taskdef.json
TASKDEF=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json --query taskDefinition.taskDefinitionArn --output text)
aws ecs update-service --cluster $APP --service $APP-api --task-definition $TASKDEF
# Web: rebuild, sync to S3 (step 8), update the headers policy hashes, then
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

## 10. Teardown (reverse order)

```bash
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"DELETE\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DNS\",\"EvaluateTargetHealth\":false}}}]}"
# CloudFront: disable, wait, delete (each step needs the current ETag).
aws cloudfront get-distribution-config --id $DIST_ID > /tmp/d.json
jq '.DistributionConfig.Enabled=false | .DistributionConfig' /tmp/d.json > /tmp/d-off.json
aws cloudfront update-distribution --id $DIST_ID --if-match $(jq -r .ETag /tmp/d.json) --distribution-config file:///tmp/d-off.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa --if-match $(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_ID --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rm s3://$WEB_BUCKET --recursive && aws s3api delete-bucket --bucket $WEB_BUCKET

aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
aws ecs delete-cluster --cluster $APP
aws logs delete-log-group --log-group-name /ecs/$APP-api

aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"DELETE\",
  \"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
aws acm delete-certificate --certificate-arn $ALB_CERT
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT   # also delete the validation CNAMEs

aws rds modify-db-instance --db-instance-identifier $APP --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP
aws rds delete-db-subnet-group --db-subnet-group-name $APP
aws secretsmanager delete-secret --secret-id $APP/database-url --recovery-window-in-days 7
aws secretsmanager delete-secret --secret-id $APP/admin-password --recovery-window-in-days 7
aws ecr delete-repository --repository-name $APP-api --force

aws iam delete-role-policy --role-name $APP-exec --policy-name read-secrets
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-exec && aws iam delete-role --role-name $APP-task

aws ec2 delete-nat-gateway --nat-gateway-id $NAT && aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $DB_SG $TASK_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $PUB_RT && aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC_ID
```

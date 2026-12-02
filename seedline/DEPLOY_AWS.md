# Deploying Seedline on AWS

Target architecture (one region, two AZs):

```
browser ──HTTPS──> CloudFront ──/*──────> S3 (web/dist, private, Origin Access Control)
                        └──/api/*, /healthz──HTTPS──> ALB (public subnets, CloudFront-only SG)
                                                    └──HTTP 8080──> ECS Fargate "seedline-api" (private subnets)
                                                                       └──5432 TLS──> RDS Postgres 16 (private subnets)
Secrets Manager: DATABASE_URL, SESSION_SECRET, admin password      ECR: seedline-api image
```

Browser traffic is same-origin (`https://app.example.com`), so the API's CSRF Origin check and `SameSite=Lax`
cookies work unchanged. Every command below uses AWS CLI v2; run them in order from the repository root.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=seedline
export DOMAIN=app.example.com                 # the public hostname (Route 53 zone you control)
export HOSTED_ZONE_ID=Z0123456789ABCDEFGHIJ
export IMAGE_TAG=$(git rev-parse --short HEAD 2>/dev/null || date +%Y%m%d%H%M)
aws configure set default.region $AWS_REGION
```

## 1. Networking (VPC, subnets, routing, security groups)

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

# NAT gateway so private tasks can pull from ECR and reach Secrets Manager / CloudWatch Logs.
# (Alternative with no NAT cost: interface VPC endpoints for ecr.api, ecr.dkr, secretsmanager, logs + S3 gateway endpoint.)
EIP=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2

# Security groups: CloudFront -> ALB:443 -> API:8080 -> RDS:5432. Nothing else is open.
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "ALB, CloudFront only" --vpc-id $VPC_ID --query GroupId --output text)
API_SG=$(aws ec2 create-security-group --group-name $APP-api --description "API tasks" --vpc-id $VPC_ID --query GroupId --output text)
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "RDS" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
aws ec2 authorize-security-group-ingress --group-id $API_SG --protocol tcp --port 8080 --source-group $ALB_SG
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $API_SG
```

## 2. ECR repository and image push

```bash
aws ecr create-repository --repository-name $APP-api \
  --image-scanning-configuration scanOnPush=true --image-tag-mutability IMMUTABLE
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
docker build --platform linux/amd64 -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG ./api
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG
```

The web app is static and goes to S3 (step 8); `web/Dockerfile` is for compose/self-hosting.

## 3. RDS Postgres 16 (private, encrypted, TLS enforced)

```bash
DB_PASSWORD=$(aws secretsmanager get-random-password --password-length 32 --exclude-punctuation --query RandomPassword --output text)
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description "$APP private" \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-parameter-group --db-parameter-group-name $APP-pg16 --db-parameter-group-family postgres16 \
  --description "$APP: TLS only, no JIT"
aws rds modify-db-parameter-group --db-parameter-group-name $APP-pg16 --parameters \
  "ParameterName=rds.force_ssl,ParameterValue=1,ApplyMethod=pending-reboot" \
  "ParameterName=jit,ParameterValue=0,ApplyMethod=immediate"
aws rds create-db-instance --db-instance-identifier $APP --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.small --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --db-name seedline --master-username seedline --master-user-password "$DB_PASSWORD" \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --db-parameter-group-name $APP-pg16 \
  --no-publicly-accessible --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP --query 'DBInstances[0].Endpoint.Address' --output text)
```

The API image ships the RDS CA bundle at `/etc/ssl/rds/global-bundle.pem`, so the connection string verifies the server.

## 4. Secrets Manager

```bash
DB_URL_ARN=$(aws secretsmanager create-secret --name $APP/database-url --query ARN --output text \
  --secret-string "postgres://seedline:$DB_PASSWORD@$DB_HOST:5432/seedline?sslmode=verify-full&sslrootcert=/etc/ssl/rds/global-bundle.pem")
SESSION_ARN=$(aws secretsmanager create-secret --name $APP/session-secret --query ARN --output text \
  --secret-string "$(aws secretsmanager get-random-password --password-length 48 --exclude-punctuation --query RandomPassword --output text)")
ADMIN_PW_ARN=$(aws secretsmanager create-secret --name $APP/admin-password --query ARN --output text \
  --secret-string "$(aws secretsmanager get-random-password --password-length 20 --exclude-punctuation --query RandomPassword --output text)")
unset DB_PASSWORD
# read the admin password once to sign in: aws secretsmanager get-secret-value --secret-id $APP/admin-password --query SecretString --output text
```

`SESSION_SECRET` peppers the SHA-256 of session tokens (the DB still stores only hashes). Rotating it signs everyone out.

## 5. IAM roles (least privilege)

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
# Execution role: pull the image, write logs, read exactly three secrets.
aws iam create-role --role-name $APP-execution --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-execution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
cat > /tmp/secrets-policy.json <<JSON
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Action":"secretsmanager:GetSecretValue",
  "Resource":["$DB_URL_ARN","$SESSION_ARN","$ADMIN_PW_ARN"]}]}
JSON
aws iam put-role-policy --role-name $APP-execution --policy-name read-app-secrets --policy-document file:///tmp/secrets-policy.json
# Task role: the API calls no AWS APIs, so it gets no permissions at all.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
EXEC_ROLE_ARN=arn:aws:iam::$ACCOUNT_ID:role/$APP-execution
TASK_ROLE_ARN=arn:aws:iam::$ACCOUNT_ID:role/$APP-task
```

## 6. TLS certificates (ACM)

```bash
# ALB certificate (regional) and CloudFront certificate (must be us-east-1). DNS-validate both in Route 53.
ALB_CERT_ARN=$(aws acm request-certificate --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --certificate-arn $ALB_CERT_ARN --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# create that CNAME in $HOSTED_ZONE_ID (same record validates both), then:
aws acm wait certificate-validated --certificate-arn $ALB_CERT_ARN
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
```

## 7. ALB, ECS cluster, task definition, service

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /healthz --health-check-interval-seconds 15 --healthy-threshold-count 2 \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
# Only CloudFront may use the ALB: a shared secret header (set on the CloudFront origin in step 8) is required.
ORIGIN_VERIFY=$(aws secretsmanager get-random-password --password-length 40 --exclude-punctuation --query RandomPassword --output text)
LISTENER_ARN=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT_ARN \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER_ARN --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_VERIFY]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN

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
  "executionRoleArn": "$EXEC_ROLE_ARN",
  "taskRoleArn": "$TASK_ROLE_ARN",
  "containerDefinitions": [{
    "name": "api",
    "image": "$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG",
    "essential": true,
    "readonlyRootFilesystem": true,
    "user": "65532:65532",
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "BIND_ADDR", "value": "0.0.0.0:8080"},
      {"name": "PUBLIC_ORIGIN", "value": "https://$DOMAIN"},
      {"name": "SEEDLINE_COOKIE_SECURE", "value": "true"},
      {"name": "SEEDLINE_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "SEED_DEMO", "value": "true"},
      {"name": "SEED_ADMIN_EMAIL", "value": "admin@$DOMAIN"},
      {"name": "RUST_LOG", "value": "info,sqlx=warn"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_URL_ARN"},
      {"name": "SESSION_SECRET", "valueFrom": "$SESSION_ARN"},
      {"name": "SEED_ADMIN_PASSWORD", "valueFrom": "$ADMIN_PW_ARN"}
    ],
    "healthCheck": {
      "command": ["CMD", "/usr/local/bin/seedline-api", "healthcheck"],
      "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 60
    },
    "logConfiguration": {
      "logDriver": "awslogs",
      "options": {"awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}
    }
  }]
}
JSON
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json
aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $APP-api \
  --desired-count 1 --launch-type FARGATE \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$API_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 90 \
  --deployment-configuration "deploymentCircuitBreaker={enable=true,rollback=true},maximumPercent=200,minimumHealthyPercent=0"
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Notes:
- Keep `desired-count 1`: the login rate limiter and the "one advance at a time" guard are in-process (ADR §2, §8).
  Advances are also serialized in the database (`FOR UPDATE NOWAIT`), so a brief overlap during deploys is safe.
- `SEEDLINE_TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer IP to `X-Forwarded-For`, then the ALB appends
  CloudFront's address; the API takes the entry two hops from the right, so spoofed left-most values are ignored.
- Set `SEED_DEMO=false` for a real (non-demo) install; migrations always run on startup.
- Rolling out a new image: push a new tag, register a new task definition revision with it, then
  `aws ecs update-service --cluster $APP --service $APP-api --task-definition $APP-api`.

## 8. Static web on S3 + CloudFront (with `/api/*` to the ALB)

```bash
BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $BUCKET \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)
```

Response headers policy (security headers on every response, static and API):

```bash
cat > /tmp/headers.json <<JSON
{
  "Name": "$APP-security-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": true, "Preload": false},
    "XSSProtection": {"Override": true, "Protection": false}
  },
  "CustomHeadersConfig": {"Quantity": 2, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true},
    {"Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true}
  ]}
}
JSON
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers.json \
  --query ResponseHeadersPolicy.Id --output text)
```

SPA fallback as a CloudFront Function on the S3 behaviour only (custom error pages would also rewrite API 404s):

```bash
cat > /tmp/spa.js <<'JS'
function handler(event) {
  var req = event.request;
  if (req.uri.indexOf('.') === -1) { req.uri = '/index.html'; }
  return req;
}
JS
aws cloudfront create-function --name $APP-spa --function-code fileb:///tmp/spa.js \
  --function-config Comment="SPA fallback",Runtime=cloudfront-js-2.0
SPA_ETAG=$(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront publish-function --name $APP-spa --if-match $SPA_ETAG
SPA_ARN=$(aws cloudfront describe-function --name $APP-spa --stage LIVE --query FunctionSummary.FunctionMetadata.FunctionARN --output text)
```

Distribution. Managed policies used: `CachingOptimized` (658327ea-f89d-4fab-a63d-7e88639e58f6) for static files,
`CachingDisabled` (4135ea2d-6df8-44a3-9df3-4b5a84be39ad) and origin request policy `AllViewerExceptHostHeader`
(b689b0a8-53d0-40ab-baf2-68738e2966ac, forwards Cookie, Origin, Content-Type and query strings) for the API.

```bash
cat > /tmp/distribution.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "$APP",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "DefaultRootObject": "index.html",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$ALB_DNS",
     "CustomHeaders": {"Quantity": 1, "Items": [{"HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_VERIFY"}]},
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60}}
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6",
    "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "FunctionAssociations": {"Quantity": 1, "Items": [{"EventType": "viewer-request", "FunctionARN": "$SPA_ARN"}]},
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}
  },
  "CacheBehaviors": {"Quantity": 2, "Items": [
    {"PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": true,
     "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
     "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac",
     "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
     "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
       "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}}},
    {"PathPattern": "/healthz", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only",
     "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
     "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
     "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}}
  ]}
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/distribution.json --query Distribution.Id --output text)
CF_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
cat > /tmp/bucket-policy.json <<JSON
{"Version":"2012-10-17","Statement":[{"Sid":"CloudFrontOAC","Effect":"Allow",
  "Principal":{"Service":"cloudfront.amazonaws.com"},"Action":"s3:GetObject","Resource":"arn:aws:s3:::$BUCKET/*",
  "Condition":{"StringEquals":{"AWS:SourceArn":"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID"}}}]}
JSON
aws s3api put-bucket-policy --bucket $BUCKET --policy file:///tmp/bucket-policy.json
```

Build and upload the web app (hashed assets cached for a year, `index.html` never cached):

```bash
(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$BUCKET/index.html --cache-control "no-cache"
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths "/index.html"
```

DNS:

```bash
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",
  \"DNSName\":\"$CF_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
```

## 9. Smoke test

```bash
curl -fsS https://$DOMAIN/healthz
ADMIN_PW=$(aws secretsmanager get-secret-value --secret-id $APP/admin-password --query SecretString --output text)
curl -fsS -c /tmp/cj -H "Origin: https://$DOMAIN" -H 'Content-Type: application/json' \
  -d "{\"email\":\"admin@$DOMAIN\",\"password\":\"$ADMIN_PW\"}" https://$DOMAIN/api/v1/auth/login
curl -fsS -b /tmp/cj https://$DOMAIN/api/v1/overview | head -c 300
curl -sI https://$DOMAIN/ | grep -iE 'content-security-policy|strict-transport|x-content-type'
```

## 10. Teardown (reverse order)

```bash
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
for td in $(aws ecs list-task-definitions --family-prefix $APP-api --query 'taskDefinitionArns[]' --output text); do
  aws ecs deregister-task-definition --task-definition $td >/dev/null; done
aws ecs delete-cluster --cluster $APP

# CloudFront: disable, wait, delete (takes several minutes)
CF_ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig > /tmp/dist-off.json
sed -i 's/"Enabled": true/"Enabled": false/' /tmp/dist-off.json
aws cloudfront update-distribution --id $DIST_ID --if-match $CF_ETAG --distribution-config file:///tmp/dist-off.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa --if-match $(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_POLICY_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rb s3://$BUCKET --force

aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN

aws rds modify-db-instance --db-instance-identifier $APP --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP
aws rds delete-db-subnet-group --db-subnet-group-name $APP
aws rds delete-db-parameter-group --db-parameter-group-name $APP-pg16

for s in database-url session-secret admin-password; do
  aws secretsmanager delete-secret --secret-id $APP/$s --force-delete-without-recovery; done
aws ecr delete-repository --repository-name $APP-api --force
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws iam delete-role-policy --role-name $APP-execution --policy-name read-app-secrets
aws iam detach-role-policy --role-name $APP-execution --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-execution
aws iam delete-role --role-name $APP-task
aws acm delete-certificate --certificate-arn $ALB_CERT_ARN
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN

aws ec2 delete-nat-gateway --nat-gateway-id $NAT
aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $DB_SG $API_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for sn in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $sn; done
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC_ID
# finally remove the Route 53 alias record for $DOMAIN (same change batch with "Action":"DELETE").
```

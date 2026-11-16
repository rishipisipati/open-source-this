# Deploying Lintel on AWS

Topology (one region, one api replica — the login rate limiter and impact semaphore are in-process, ADR §8):

```
browser ──HTTPS──> CloudFront (lintel.example.com, ACM us-east-1, response-headers policy)
                     ├─ default  (*)       -> S3 bucket (SPA, private, Origin Access Control) + SPA-rewrite function
                     ├─ /api/*             -> ALB (origin.lintel.example.com, HTTPS) -> ECS Fargate api :8080
                     └─ /oidc/*            -> ALB                                     -> ECS Fargate api :8080
ECS task (private subnets, NAT egress) ──TLS──> RDS PostgreSQL 16 (private subnets)
Secrets Manager: DATABASE_URL, LINTEL_SECRET_KEY   ·   ECR: lintel-api image   ·   CloudWatch Logs
```

The SPA, `/api` and `/oidc` share one origin (`https://lintel.example.com`), so the session cookie stays first-party
and the API's Origin check (`LINTEL_PUBLIC_URL`) passes. Every command below is AWS CLI v2; run them in order in one
shell. Replace the values in the first block.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export DOMAIN=lintel.example.com              # what users type
export ORIGIN_DOMAIN=origin.lintel.example.com  # ALB hostname CloudFront connects to
export HOSTED_ZONE_ID=Z0123456789EXAMPLE        # Route 53 zone for example.com
export APP=lintel
export IMAGE_TAG=$(git rev-parse --short HEAD 2>/dev/null || echo v1)
export ORIGIN_SECRET=$(openssl rand -hex 24)    # CloudFront -> ALB shared header value
```

## 1. Networking (VPC, 2 public + 2 private subnets, IGW, one NAT gateway)

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.42.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames '{"Value":true}'
read AZ1 AZ2 <<<"$(aws ec2 describe-availability-zones --query 'AvailabilityZones[0:2].ZoneName' --output text)"

PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.42.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW_ID=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --vpc-id $VPC_ID --internet-gateway-id $IGW_ID
PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW_ID
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

EIP_ALLOC=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT_ID=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP_ALLOC --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT_ID
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT_ID
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2
```

Security groups — ALB only from CloudFront's origin-facing prefix list; api only from the ALB; RDS only from the api:

```bash
CF_PL=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "ALB from CloudFront" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
API_SG=$(aws ec2 create-security-group --group-name $APP-api --description "api from ALB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $API_SG --protocol tcp --port 8080 --source-group $ALB_SG
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "db from api" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $API_SG
```

## 2. RDS PostgreSQL 16 (private, encrypted, TLS enforced)

```bash
DB_PASSWORD=$(aws secretsmanager get-random-password --password-length 40 --exclude-punctuation --query RandomPassword --output text)
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description "$APP private" \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-parameter-group --db-parameter-group-name $APP-pg16 --db-parameter-group-family postgres16 \
  --description "$APP: force TLS"
aws rds modify-db-parameter-group --db-parameter-group-name $APP-pg16 \
  --parameters "ParameterName=rds.force_ssl,ParameterValue=1,ApplyMethod=immediate"
aws rds create-db-instance --db-instance-identifier $APP --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.micro --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --master-username lintel --master-user-password "$DB_PASSWORD" --db-name lintel \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --db-parameter-group-name $APP-pg16 \
  --no-publicly-accessible --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP --query 'DBInstances[0].Endpoint.Address' --output text)
```

The api image ships the RDS CA bundle at `/etc/ssl/rds-global-bundle.pem`, so the connection verifies the server.

## 3. Secrets Manager

```bash
DB_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://lintel:${DB_PASSWORD}@${DB_HOST}:5432/lintel?sslmode=verify-full&sslrootcert=/etc/ssl/rds-global-bundle.pem" \
  --query ARN --output text)
KEY_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/secret-key \
  --secret-string "$(openssl rand -base64 48)" --query ARN --output text)
unset DB_PASSWORD
```

`LINTEL_SECRET_KEY` encrypts the OIDC signing key in the database: never rotate it without re-keying (the api refuses
to start if it cannot decrypt the stored key).

## 4. ECR: build and push the api image

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --image-tag-mutability IMMUTABLE
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
docker build --platform linux/arm64 -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG ./api
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$IMAGE_TAG
```

(Build on/for arm64 to match the Graviton Fargate task below, or use `linux/amd64` and `cpuArchitecture=X86_64`.)

## 5. IAM: task execution role (pull image, read the two secrets, write logs) and task role (no AWS access)

```bash
cat > /tmp/ecs-trust.json <<'EOF'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
EOF
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name $APP-exec --policy-name read-secrets --policy-document "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",
                 \"Resource\":[\"$DB_SECRET_ARN\",\"$KEY_SECRET_ARN\"]}]}"
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
EXEC_ROLE_ARN=$(aws iam get-role --role-name $APP-exec --query Role.Arn --output text)
TASK_ROLE_ARN=$(aws iam get-role --role-name $APP-task --query Role.Arn --output text)
```

## 6. ACM certificates (DNS-validated)

```bash
# ALB certificate, in the deployment region
ALB_CERT_ARN=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN --validation-method DNS --query CertificateArn --output text)
# CloudFront certificate, must be in us-east-1
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
sleep 10
for pair in "$ALB_CERT_ARN $AWS_REGION" "$CF_CERT_ARN us-east-1"; do
  set -- $pair
  read NAME VALUE <<<"$(aws acm describe-certificate --region $2 --certificate-arn $1 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord.[Name,Value]' --output text)"
  aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
    \"ResourceRecordSet\":{\"Name\":\"$NAME\",\"Type\":\"CNAME\",\"TTL\":300,\"ResourceRecords\":[{\"Value\":\"$VALUE\"}]}}]}"
done
aws acm wait certificate-validated --certificate-arn $ALB_CERT_ARN
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
```

## 7. ALB, target group, health check, listener

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID --target-type ip \
  --health-check-path /healthz --health-check-interval-seconds 15 --healthy-threshold-count 2 \
  --unhealthy-threshold-count 3 --matcher HttpCode=200 --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN --attributes Key=deregistration_delay.timeout_seconds,Value=15
# Default action rejects anything that did not come through CloudFront (secret header), rule forwards the rest.
LISTENER_ARN=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT_ARN \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER_ARN --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_SECRET]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN
read ALB_DNS ALB_ZONE <<<"$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN \
  --query 'LoadBalancers[0].[DNSName,CanonicalHostedZoneId]' --output text)"
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$ORIGIN_DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 8. ECS Fargate: cluster, logs, task definition, service

`LINTEL_TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer IP to `X-Forwarded-For`, the ALB appends CloudFront's
address, so the client is the second entry from the right. `CloudFront-Viewer-Country` is set by CloudFront itself
(origin request policy below) and feeds the `country` policy condition.

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<EOF
{
  "family": "$APP-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "512", "memory": "1024",
  "runtimePlatform": {"cpuArchitecture": "ARM64", "operatingSystemFamily": "LINUX"},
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
      {"name": "LINTEL_PUBLIC_URL", "value": "https://$DOMAIN"},
      {"name": "LINTEL_COOKIE_SECURE", "value": "true"},
      {"name": "LINTEL_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "LINTEL_COUNTRY_HEADER", "value": "CloudFront-Viewer-Country"},
      {"name": "LINTEL_SEED", "value": "false"},
      {"name": "RUST_LOG", "value": "info,tower_http=info,sqlx=warn"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_SECRET_ARN"},
      {"name": "LINTEL_SECRET_KEY", "valueFrom": "$KEY_SECRET_ARN"}
    ],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/lintel-api", "--healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 30},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
EOF
TASKDEF_ARN=$(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json \
  --query taskDefinition.taskDefinitionArn --output text)

# Exactly one replica (in-process rate limiter). Rolling deploys briefly run 0 -> 1 to keep that invariant.
aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $TASKDEF_ARN \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --deployment-configuration "maximumPercent=100,minimumHealthyPercent=0,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$API_SG],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60
aws ecs wait services-stable --cluster $APP --services $APP-api
```

Migrations run at api start (embedded `sqlx::migrate!`). For a demo install set `LINTEL_SEED=true` once
(idempotent) and add `LINTEL_SEED_ADMIN_PASSWORD` as a third secret.

## 9. S3 bucket for the SPA

```bash
BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $BUCKET \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'
aws s3api put-bucket-ownership-controls --bucket $BUCKET --ownership-controls 'Rules=[{ObjectOwnership=BucketOwnerEnforced}]'

(cd web && npm ci && npm run build)
aws s3 sync web/dist/assets s3://$BUCKET/assets --delete --cache-control "public,max-age=31536000,immutable"
aws s3 sync web/dist s3://$BUCKET --delete --exclude "assets/*" --cache-control "no-cache"
```

## 10. CloudFront: OAC, SPA rewrite function, policies, distribution

```bash
OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

# SPA history fallback for the S3 behaviour only (API 404s stay problem+json).
cat > /tmp/spa.js <<'EOF'
function handler(event) {
  var r = event.request;
  if (r.uri.indexOf('.') === -1) { r.uri = '/index.html'; }
  return r;
}
EOF
aws cloudfront create-function --name $APP-spa --function-config Comment="SPA fallback",Runtime=cloudfront-js-2.0 \
  --function-code fileb:///tmp/spa.js
ETAG=$(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront publish-function --name $APP-spa --if-match $ETAG
SPA_FN_ARN=$(aws cloudfront describe-function --name $APP-spa --stage LIVE --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

# API behaviours: nothing is cached (api sends Cache-Control: no-store); Authorization (OIDC token/userinfo),
# cookies and query strings reach the origin. Max TTL 1 s is what allows headers in the cache key.
API_CACHE_ID=$(aws cloudfront create-cache-policy --cache-policy-config '{
  "Name":"'$APP'-api-passthrough","MinTTL":0,"DefaultTTL":0,"MaxTTL":1,
  "ParametersInCacheKeyAndForwardedToOrigin":{
    "EnableAcceptEncodingGzip":true,"EnableAcceptEncodingBrotli":true,
    "HeadersConfig":{"HeaderBehavior":"whitelist","Headers":{"Quantity":1,"Items":["Authorization"]}},
    "CookiesConfig":{"CookieBehavior":"all"},
    "QueryStringsConfig":{"QueryStringBehavior":"all"}}}' --query CachePolicy.Id --output text)
API_ORP_ID=$(aws cloudfront create-origin-request-policy --origin-request-policy-config '{
  "Name":"'$APP'-api-origin",
  "HeadersConfig":{"HeaderBehavior":"whitelist","Headers":{"Quantity":5,
    "Items":["Origin","Content-Type","Accept","User-Agent","CloudFront-Viewer-Country"]}},
  "CookiesConfig":{"CookieBehavior":"all"},
  "QueryStringsConfig":{"QueryStringBehavior":"all"}}' --query OriginRequestPolicy.Id --output text)

# Security headers for every response (SPA and API).
RHP_ID=$(aws cloudfront create-response-headers-policy --response-headers-policy-config '{
  "Name":"'$APP'-security",
  "SecurityHeadersConfig":{
    "ContentSecurityPolicy":{"Override":true,"ContentSecurityPolicy":"default-src '"'"'self'"'"'; script-src '"'"'self'"'"'; style-src '"'"'self'"'"' '"'"'unsafe-inline'"'"'; img-src '"'"'self'"'"' data:; font-src '"'"'self'"'"' data:; connect-src '"'"'self'"'"'; frame-ancestors '"'"'none'"'"'; base-uri '"'"'self'"'"'; form-action '"'"'self'"'"'; object-src '"'"'none'"'"'"},
    "StrictTransportSecurity":{"Override":true,"AccessControlMaxAgeSec":63072000,"IncludeSubdomains":true,"Preload":false},
    "ContentTypeOptions":{"Override":true},
    "FrameOptions":{"Override":true,"FrameOption":"DENY"},
    "ReferrerPolicy":{"Override":true,"ReferrerPolicy":"no-referrer"},
    "XSSProtection":{"Override":true,"Protection":false}},
  "CustomHeadersConfig":{"Quantity":2,"Items":[
    {"Header":"Permissions-Policy","Value":"camera=(), microphone=(), geolocation=(), payment=(), usb=()","Override":true},
    {"Header":"Cross-Origin-Opener-Policy","Value":"same-origin","Override":true}]},
  "ServerTimingHeadersConfig":{"Enabled":false}}' --query ResponseHeadersPolicy.Id --output text)

CACHING_OPTIMIZED=658327ea-f89d-4fab-a63d-7e88639e58f6   # AWS managed cache policy for the static SPA
api_behavior() { cat <<EOF
{"PathPattern":"$1","TargetOriginId":"alb","ViewerProtocolPolicy":"https-only",
 "AllowedMethods":{"Quantity":7,"Items":["GET","HEAD","OPTIONS","PUT","PATCH","POST","DELETE"],
                   "CachedMethods":{"Quantity":2,"Items":["GET","HEAD"]}},
 "CachePolicyId":"$API_CACHE_ID","OriginRequestPolicyId":"$API_ORP_ID","ResponseHeadersPolicyId":"$RHP_ID",
 "Compress":true}
EOF
}
cat > /tmp/dist.json <<EOF
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "$APP",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only",
                        "MinimumProtocolVersion": "TLSv1.2_2021"},
  "DefaultRootObject": "index.html",
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "spa", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "alb", "DomainName": "$ORIGIN_DOMAIN",
     "CustomHeaders": {"Quantity": 1, "Items": [{"HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_SECRET"}]},
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
                            "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]},
                            "OriginReadTimeout": 30, "OriginKeepaliveTimeout": 5}}]},
  "DefaultCacheBehavior": {"TargetOriginId": "spa", "ViewerProtocolPolicy": "redirect-to-https",
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"], "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
    "CachePolicyId": "$CACHING_OPTIMIZED", "ResponseHeadersPolicyId": "$RHP_ID", "Compress": true,
    "FunctionAssociations": {"Quantity": 1, "Items": [{"EventType": "viewer-request", "FunctionARN": "$SPA_FN_ARN"}]}},
  "CacheBehaviors": {"Quantity": 2, "Items": [$(api_behavior '/api/*'), $(api_behavior '/oidc/*')]}
}
EOF
read DIST_ID DIST_DOMAIN <<<"$(aws cloudfront create-distribution --distribution-config file:///tmp/dist.json \
  --query 'Distribution.[Id,DomainName]' --output text)"

# Let only this distribution read the bucket.
aws s3api put-bucket-policy --bucket $BUCKET --policy "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},
    \"Action\":\"s3:GetObject\",\"Resource\":\"arn:aws:s3:::$BUCKET/*\",
    \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID\"}}}]}"

aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",
  \"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
```

## 11. Verify

```bash
curl -sI https://$DOMAIN/ | grep -iE 'content-security-policy|strict-transport'
curl -s https://$DOMAIN/oidc/.well-known/openid-configuration | jq -r .issuer   # https://lintel.example.com/oidc
curl -s -o /dev/null -w '%{http_code}\n' https://$DOMAIN/api/v1/auth/me          # 401
curl -s -o /dev/null -w '%{http_code}\n' https://$ORIGIN_DOMAIN/api/v1/auth/me   # 403 (no CloudFront header)
```

First admin without the demo seed: run one task with `LINTEL_SEED=true` and `LINTEL_SEED_ADMIN_PASSWORD`, sign in as
`admin@lintel.dev`, create your own admin, then suspend the demo one — or insert an admin row via a bastion.

## 12. Updating

```bash
docker build --platform linux/arm64 -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$NEW_TAG ./api
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$NEW_TAG
sed "s/:$IMAGE_TAG\"/:$NEW_TAG\"/" /tmp/taskdef.json > /tmp/taskdef-new.json
aws ecs update-service --cluster $APP --service $APP-api \
  --task-definition $(aws ecs register-task-definition --cli-input-json file:///tmp/taskdef-new.json --query taskDefinition.taskDefinitionArn --output text)
# SPA:
(cd web && npm ci && npm run build) && aws s3 sync web/dist/assets s3://$BUCKET/assets --cache-control "public,max-age=31536000,immutable" \
  && aws s3 sync web/dist s3://$BUCKET --delete --exclude "assets/*" --cache-control "no-cache" \
  && aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

## 13. Teardown (reverse order)

```bash
# CloudFront (must be disabled before delete)
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig | jq '.Enabled=false' > /tmp/dist-off.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dist-off.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa --if-match $(aws cloudfront describe-function --name $APP-spa --query ETag --output text)
aws cloudfront delete-cache-policy --id $API_CACHE_ID --if-match $(aws cloudfront get-cache-policy --id $API_CACHE_ID --query ETag --output text)
aws cloudfront delete-origin-request-policy --id $API_ORP_ID --if-match $(aws cloudfront get-origin-request-policy --id $API_ORP_ID --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $RHP_ID --if-match $(aws cloudfront get-response-headers-policy --id $RHP_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rb s3://$BUCKET --force

# ECS, ALB
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
aws ecs delete-cluster --cluster $APP
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws ecr delete-repository --repository-name $APP-api --force

# RDS (final snapshot kept)
aws rds modify-db-instance --db-instance-identifier $APP --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP
aws rds delete-db-subnet-group --db-subnet-group-name $APP
aws rds delete-db-parameter-group --db-parameter-group-name $APP-pg16

# Secrets, IAM, certificates, DNS records (delete the Route 53 records for $DOMAIN, $ORIGIN_DOMAIN and the ACM CNAMEs)
aws secretsmanager delete-secret --secret-id $APP/database-url --force-delete-without-recovery
aws secretsmanager delete-secret --secret-id $APP/secret-key --force-delete-without-recovery
aws iam delete-role-policy --role-name $APP-exec --policy-name read-secrets
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-exec
aws iam delete-role --role-name $APP-task
aws acm delete-certificate --certificate-arn $ALB_CERT_ARN
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN

# Network
aws ec2 delete-nat-gateway --nat-gateway-id $NAT_ID
aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT_ID
aws ec2 release-address --allocation-id $EIP_ALLOC
for sg in $DB_SG $API_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW_ID --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW_ID
aws ec2 delete-vpc --vpc-id $VPC_ID
```

## Notes
- **Security headers** come from the CloudFront response-headers policy (§10) in AWS and from `web/nginx.conf` under
  docker compose; the policies are the same (CSP, HSTS, nosniff, DENY framing, no-referrer, Permissions-Policy, COOP).
- **Client IP / zones**: `LINTEL_TRUSTED_PROXY_HOPS` must equal the number of proxies that append to
  `X-Forwarded-For` (2 here, 1 under compose, 0 when the api is reached directly). A wrong value lets clients pick
  their own IP — and therefore their network zone and login rate-limit bucket.
- **Single replica**: keep `desired-count 1`. Sessions live in Postgres, so a task restart signs nobody out.
- Costs to watch: NAT gateway (hourly + data) and RDS; for a lab, VPC endpoints for ECR/Logs/Secrets Manager/S3
  can replace the NAT gateway.

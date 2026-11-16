# Deploying Muster on AWS

Target layout (one region, two AZs):

```
viewer ──HTTPS──> CloudFront (muster.example.com, ACM us-east-1, response-headers policy)
                   ├── default behavior  -> S3 bucket (SPA, private, Origin Access Control)
                   └── /api/*            -> ALB (HTTPS, ACM regional, idle timeout 3600 s, secret header rule)
                                              └── ECS Fargate service "muster-api" (1 task, private subnets)
                                                     └── RDS PostgreSQL 16 (private subnets, TLS)
Secrets Manager: DATABASE_URL, demo admin password.  ECR: muster-api image.  CloudWatch Logs: /ecs/muster-api.
```

The console and the API share one origin (`https://muster.example.com`), so the session cookie stays
`SameSite=Lax` + `Secure`, and the API's Origin check compares against that single origin.

> Run exactly **one** API task. The ticker, the simulator and the SSE broadcaster live in-process
> (ADR-001 §1); a second task would double-simulate and split the live stream.

All commands are AWS CLI v2 in bash. Fill in the variables first; later steps reuse IDs captured
into shell variables, so run them in one shell session (or write the IDs down).

```bash
export AWS_REGION=eu-west-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export DOMAIN=muster.example.com            # console + API (CloudFront)
export API_ORIGIN_DOMAIN=api-origin.muster.example.com   # ALB name CloudFront connects to
export HOSTED_ZONE_ID=Z0123456789EXAMPLE    # Route 53 zone for example.com
export APP=muster
export ORIGIN_SECRET=$(openssl rand -hex 24) # CloudFront -> ALB shared header value
```

## 1. Networking (VPC, subnets, NAT, security groups)

```bash
VPC_ID=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 \
  --tag-specifications "ResourceType=vpc,Tags=[{Key=Name,Value=$APP}]" --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC_ID --enable-dns-hostnames

AZ1=${AWS_REGION}a; AZ2=${AWS_REGION}b
PUB1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC_ID --cidr-block 10.40.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --vpc-id $VPC_ID --internet-gateway-id $IGW
PUB_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PUB_RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $PUB_RT --subnet-id $PUB2

# One NAT gateway lets private tasks reach ECR, Secrets Manager and CloudWatch.
# (Cheaper alternative: interface VPC endpoints for ecr.api, ecr.dkr, secretsmanager, logs + an S3 gateway endpoint.)
EIP=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
PRIV_RT=$(aws ec2 create-route-table --vpc-id $VPC_ID --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $PRIV_RT --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $PRIV_RT --subnet-id $PRIV2

# Security groups: ALB <- CloudFront only; tasks <- ALB only; RDS <- tasks only.
CF_PREFIX=$(aws ec2 describe-managed-prefix-lists \
  --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "Muster ALB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PREFIX}]"
TASK_SG=$(aws ec2 create-security-group --group-name $APP-task --description "Muster API tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 8080 --source-group $ALB_SG
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "Muster RDS" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
```

## 2. RDS PostgreSQL 16

```bash
DB_PASSWORD=$(aws secretsmanager get-random-password --password-length 32 --exclude-punctuation \
  --query RandomPassword --output text)
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description "Muster" \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-instance --db-instance-identifier $APP --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.small --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --db-name muster --master-username muster --master-user-password "$DB_PASSWORD" \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection --copy-tags-to-snapshot
aws rds wait db-instance-available --db-instance-identifier $APP
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP \
  --query 'DBInstances[0].Endpoint.Address' --output text)
```

The API image ships the RDS CA bundle at `/etc/ssl/certs/rds-global-bundle.pem`, so the connection
verifies the server certificate.

## 3. Secrets Manager

```bash
DB_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://muster:${DB_PASSWORD}@${DB_HOST}:5432/muster?sslmode=verify-full&sslrootcert=/etc/ssl/certs/rds-global-bundle.pem" \
  --query ARN --output text)
# Bootstrap admin password (min 12 chars). Only used when MUSTER_SEED=true creates the admin.
ADMIN_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/admin-password \
  --secret-string "$(aws secretsmanager get-random-password --password-length 24 --query RandomPassword --output text)" \
  --query ARN --output text)
unset DB_PASSWORD
```

## 4. ECR and the API image

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true \
  --image-tag-mutability IMMUTABLE
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com
export TAG=$(git rev-parse --short HEAD 2>/dev/null || date +%Y%m%d%H%M)
export IMAGE=$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$TAG
docker buildx build --platform linux/arm64 -t $IMAGE --push ./api
```

The build needs no database: queries are checked against the committed `api/.sqlx` data (`SQLX_OFFLINE=true`).

## 5. IAM roles

```bash
cat > /tmp/ecs-trust.json <<'EOF'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
EOF
aws iam create-role --role-name $APP-task-execution --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-task-execution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
cat > /tmp/secrets-policy.json <<EOF
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Action":"secretsmanager:GetSecretValue",
  "Resource":["$DB_SECRET_ARN","$ADMIN_SECRET_ARN"]}]}
EOF
aws iam put-role-policy --role-name $APP-task-execution --policy-name read-muster-secrets \
  --policy-document file:///tmp/secrets-policy.json
# The task itself calls no AWS APIs: an empty task role keeps it least-privilege.
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
EXEC_ROLE_ARN=arn:aws:iam::$ACCOUNT_ID:role/$APP-task-execution
TASK_ROLE_ARN=arn:aws:iam::$ACCOUNT_ID:role/$APP-task
```

## 6. Certificates (ACM)

CloudFront needs its certificate in **us-east-1**; the ALB needs one in the deployment region.

```bash
CF_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN \
  --validation-method DNS --query CertificateArn --output text)
ALB_CERT_ARN=$(aws acm request-certificate --domain-name $API_ORIGIN_DOMAIN \
  --validation-method DNS --query CertificateArn --output text)
# Create the DNS validation CNAMEs (repeat for each certificate, with --region us-east-1 for the first):
aws acm describe-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN \
  --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
aws acm describe-certificate --certificate-arn $ALB_CERT_ARN \
  --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# -> aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch '{"Changes":[{"Action":"UPSERT","ResourceRecordSet":{"Name":"<Name>","Type":"CNAME","TTL":300,"ResourceRecords":[{"Value":"<Value>"}]}}]}'
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT_ARN
aws acm wait certificate-validated --certificate-arn $ALB_CERT_ARN
```

## 7. Load balancer (idle timeout for SSE)

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
# SSE: the API sends a ping every 15 s, and the ALB must never cut a quiet stream before that.
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN --attributes \
  Key=idle_timeout.timeout_seconds,Value=3600 Key=routing.http.drop_invalid_header_fields.enabled,Value=true
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /healthz --health-check-interval-seconds 15 \
  --healthy-threshold-count 2 --matcher HttpCode=200 --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN \
  --attributes Key=deregistration_delay.timeout_seconds,Value=15
# Default action rejects; only requests carrying CloudFront's secret header reach the API.
LISTENER_ARN=$(aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --certificates CertificateArn=$ALB_CERT_ARN --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 \
  --default-actions 'Type=fixed-response,FixedResponseConfig={StatusCode=403,ContentType=text/plain,MessageBody=forbidden}' \
  --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 create-rule --listener-arn $LISTENER_ARN --priority 10 \
  --conditions "Field=http-header,HttpHeaderConfig={HttpHeaderName=X-Origin-Verify,Values=[$ORIGIN_SECRET]}" \
  --actions Type=forward,TargetGroupArn=$TG_ARN
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$API_ORIGIN_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",
  \"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 8. ECS Fargate (cluster, task definition, service)

`MUSTER_TRUSTED_PROXY_HOPS=2`: CloudFront appends the viewer IP to `X-Forwarded-For` and the ALB appends
CloudFront's address, so the client is the second entry from the right. The login rate limiter relies on it.

```bash
aws ecs create-cluster --cluster-name $APP --settings name=containerInsights,value=enabled
aws logs create-log-group --log-group-name /ecs/$APP-api
aws logs put-retention-policy --log-group-name /ecs/$APP-api --retention-in-days 30

cat > /tmp/taskdef.json <<EOF
{
  "family": "$APP-api",
  "requiresCompatibilities": ["FARGATE"],
  "networkMode": "awsvpc",
  "cpu": "512", "memory": "1024",
  "runtimePlatform": {"cpuArchitecture": "ARM64", "operatingSystemFamily": "LINUX"},
  "executionRoleArn": "$EXEC_ROLE_ARN",
  "taskRoleArn": "$TASK_ROLE_ARN",
  "containerDefinitions": [{
    "name": "api",
    "image": "$IMAGE",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "MUSTER_BIND", "value": "0.0.0.0:8080"},
      {"name": "MUSTER_PUBLIC_ORIGIN", "value": "https://$DOMAIN"},
      {"name": "MUSTER_COOKIE_SECURE", "value": "true"},
      {"name": "MUSTER_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "MUSTER_SEED", "value": "true"},
      {"name": "MUSTER_SIMULATOR", "value": "on"},
      {"name": "MUSTER_ADMIN_EMAIL", "value": "admin@$DOMAIN"},
      {"name": "RUST_LOG", "value": "info,sqlx=warn,tower_http=info"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$DB_SECRET_ARN"},
      {"name": "MUSTER_ADMIN_PASSWORD", "valueFrom": "$ADMIN_SECRET_ARN"}
    ],
    "healthCheck": {"command": ["/usr/local/bin/muster-api", "healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 90},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
EOF
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json

# Exactly one task (in-process ticker/simulator/SSE). Rolling deploys briefly run 0 tasks.
aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $APP-api \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --deployment-configuration "minimumHealthyPercent=0,maximumPercent=100,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$TASK_SG],assignPublicIp=DISABLED}" \
  --load-balancers targetGroupArn=$TG_ARN,containerName=api,containerPort=8080 \
  --health-check-grace-period-seconds 90
aws ecs wait services-stable --cluster $APP --services $APP-api
```

For a real fleet set `MUSTER_SIMULATOR=off` and `MUSTER_SEED=false` (keep `MUSTER_SEED=true` once to create the admin).

## 9. SPA on S3 + CloudFront (with a response-headers policy)

```bash
BUCKET=$APP-console-$ACCOUNT_ID
aws s3api create-bucket --bucket $BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $BUCKET --server-side-encryption-configuration \
  '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

cat > /tmp/headers-policy.json <<'EOF'
{
  "Name": "muster-security-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "strict-origin-when-cross-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 63072000, "IncludeSubdomains": true, "Preload": false}
  },
  "CustomHeadersConfig": {"Quantity": 1, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=()", "Override": true}]}
}
EOF
HEADERS_POLICY_ID=$(aws cloudfront create-response-headers-policy \
  --response-headers-policy-config file:///tmp/headers-policy.json --query ResponseHeadersPolicy.Id --output text)

# Managed policies: CachingOptimized (SPA), CachingDisabled + AllViewerExceptHostHeader (API: cookies, Origin, query).
# SPA history routing: rewrite extension-less paths to /index.html on the SPA behavior only
# (a distribution-wide custom error page would also rewrite the API's 403/404 problem responses).
cat > /tmp/spa-routing.js <<'JS'
function handler(event) {
  var request = event.request;
  if (request.uri.indexOf('.') === -1) { request.uri = '/index.html'; }
  return request;
}
JS
aws cloudfront create-function --name $APP-spa-routing \
  --function-config Comment="Muster SPA routing",Runtime=cloudfront-js-2.0 --function-code fileb:///tmp/spa-routing.js
aws cloudfront publish-function --name $APP-spa-routing \
  --if-match $(aws cloudfront describe-function --name $APP-spa-routing --query ETag --output text)
SPA_FN_ARN=$(aws cloudfront describe-function --name $APP-spa-routing --stage LIVE \
  --query FunctionSummary.FunctionMetadata.FunctionARN --output text)

CACHE_OPTIMIZED=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_DISABLED=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ALL_VIEWER_EXCEPT_HOST=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/distribution.json <<EOF
{
  "CallerReference": "$APP-$(date +%s)",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "DefaultRootObject": "index.html",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "spa", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$API_ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60, "OriginKeepaliveTimeout": 60},
     "CustomHeaders": {"Quantity": 1, "Items": [{"HeaderName": "X-Origin-Verify", "HeaderValue": "$ORIGIN_SECRET"}]}}
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "spa", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "$CACHE_OPTIMIZED", "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]},
    "FunctionAssociations": {"Quantity": 1, "Items": [{"EventType": "viewer-request", "FunctionARN": "$SPA_FN_ARN"}]}
  },
  "CacheBehaviors": {"Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": false,
    "CachePolicyId": "$CACHE_DISABLED", "OriginRequestPolicyId": "$ALL_VIEWER_EXCEPT_HOST",
    "ResponseHeadersPolicyId": "$HEADERS_POLICY_ID",
    "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "PATCH", "POST", "DELETE"],
                       "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}}
  }]},
  "Comment": "Muster console + API"
}
EOF
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/distribution.json \
  --query Distribution.Id --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
cat > /tmp/bucket-policy.json <<EOF
{"Version":"2012-10-17","Statement":[{"Sid":"CloudFrontRead","Effect":"Allow",
  "Principal":{"Service":"cloudfront.amazonaws.com"},"Action":"s3:GetObject","Resource":"arn:aws:s3:::$BUCKET/*",
  "Condition":{"StringEquals":{"AWS:SourceArn":"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID"}}}]}
EOF
aws s3api put-bucket-policy --bucket $BUCKET --policy file:///tmp/bucket-policy.json

# DNS for the console (CloudFront's hosted zone id is always Z2FDTNDATAQYW2).
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",
  \"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"

# Build and upload the SPA: hashed assets cached for a year, index.html never cached.
(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$BUCKET/index.html --cache-control "no-cache"
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

Notes:
- The viewer-request function gives the SPA history routing; `/api/*` is untouched, so API errors reach the
  client as problem+json.
- The response-headers policy is attached to both behaviors, so API responses get the same security headers.
- SSE through CloudFront: the stream is not cached (CachingDisabled) and the 15 s ping stays well inside the
  60 s origin read timeout.

## 10. Smoke test

```bash
curl -sI https://$DOMAIN | grep -iE 'content-security-policy|x-content-type-options|referrer-policy'
ADMIN_PW=$(aws secretsmanager get-secret-value --secret-id $APP/admin-password --query SecretString --output text)
curl -s -c /tmp/mc -H "Origin: https://$DOMAIN" -H 'content-type: application/json' \
  -d "{\"email\":\"admin@$DOMAIN\",\"password\":\"$ADMIN_PW\"}" https://$DOMAIN/api/auth/login
curl -s -b /tmp/mc https://$DOMAIN/api/fleet | head -c 300; echo
timeout 10 curl -sN -b /tmp/mc https://$DOMAIN/api/fleet/stream | head -n 6
```

## 11. Updating

```bash
docker buildx build --platform linux/arm64 -t $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:$NEW_TAG --push ./api
# edit "image" in /tmp/taskdef.json, then:
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json
aws ecs update-service --cluster $APP --service $APP-api --task-definition $APP-api
```
Migrations run automatically at start (embedded sqlx migrations).

## 12. Teardown (reverse order)

```bash
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs wait services-inactive --cluster $APP --services $APP-api
aws ecs delete-cluster --cluster $APP
for td in $(aws ecs list-task-definitions --family-prefix $APP-api --query taskDefinitionArns --output text); do
  aws ecs deregister-task-definition --task-definition $td >/dev/null; done

aws elbv2 delete-listener --listener-arn $LISTENER_ARN
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN

# CloudFront: disable, wait, delete (needs the current ETag each time).
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig \
  | jq '.Enabled=false' > /tmp/dist-disabled.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dist-disabled.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID \
  --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HEADERS_POLICY_ID \
  --if-match $(aws cloudfront get-response-headers-policy --id $HEADERS_POLICY_ID --query ETag --output text)
aws cloudfront delete-function --name $APP-spa-routing \
  --if-match $(aws cloudfront describe-function --name $APP-spa-routing --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID \
  --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rm s3://$BUCKET --recursive && aws s3api delete-bucket --bucket $BUCKET

aws rds modify-db-instance --db-instance-identifier $APP --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier $APP --final-db-snapshot-identifier $APP-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier $APP
aws rds delete-db-subnet-group --db-subnet-group-name $APP

aws secretsmanager delete-secret --secret-id $APP/database-url --recovery-window-in-days 7
aws secretsmanager delete-secret --secret-id $APP/admin-password --recovery-window-in-days 7
aws ecr delete-repository --repository-name $APP-api --force
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws iam delete-role-policy --role-name $APP-task-execution --policy-name read-muster-secrets
aws iam detach-role-policy --role-name $APP-task-execution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-task-execution
aws iam delete-role --role-name $APP-task
aws acm delete-certificate --certificate-arn $ALB_CERT_ARN
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT_ARN
# Also delete the Route 53 records created above (A aliases + validation CNAMEs) with Action=DELETE.

aws ec2 delete-nat-gateway --nat-gateway-id $NAT
aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $DB_SG $TASK_SG $ALB_SG; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $PUB_RT
aws ec2 delete-route-table --route-table-id $PRIV_RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC_ID
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC_ID
```

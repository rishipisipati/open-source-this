# Hosting Fogline on AWS (optional)

Fogline is built to run on your own machine: `docker compose up`, the game posts to `127.0.0.1`, nothing leaves the computer. Use this guide only if you want to review your games from anywhere. Once it is hosted, your match data lives in your AWS account and the game sends every packet over the internet to that URL.

What you get:

```
browser ─┐                        ┌─ /*      → S3 (web build, private, OAC)
Dota GSI ┴─ HTTPS ─ CloudFront ───┤
                                  └─ /api/*  → ALB (HTTPS, CloudFront-only) → ECS Fargate (1 task) → RDS Postgres 16
```

Honest limits:
- **One API task only.** The ingest worker, live view and simulator live in that process's memory. The service below runs `desired-count 1` with `minimumHealthyPercent 0`, so a deploy has a short gap. Packets in that gap are lost; the match continues when packets come back (it times out as incomplete after 5 minutes).
- **Database TLS is off.** The API image is built without a TLS client for Postgres (to keep dependencies small), so the parameter group sets `rds.force_ssl=0`. The database sits in private subnets and only accepts the API task's security group. If you need TLS on that hop, enable the `tls-rustls` feature of `sqlx` in `api/server/Cargo.toml`, ship the RDS CA bundle in the image, and use `?sslmode=verify-full&sslrootcert=...` in `DATABASE_URL`.
- **Cost:** roughly 40-50 USD a month in most regions (ALB, `db.t4g.micro`, a 0.25 vCPU task, public IPv4 addresses). CloudFront and S3 are a few cents at this traffic.
- The API tasks get public IPs (no NAT gateway, to save about 35 USD a month), but their security group only admits the load balancer.

You need: AWS CLI v2, Docker, `jq`, `openssl`, Node 22 for the web build, and a Route 53 hosted zone for your domain.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export ACCOUNT=$(aws sts get-caller-identity --query Account --output text)
export DOMAIN=fogline.example.com              # you open this; the game posts here
export ORIGIN_DOMAIN=origin.fogline.example.com # the ALB; only CloudFront talks to it
export ZONE_ID=Z0123456789ABCDEFGHIJ            # Route 53 hosted zone of example.com
export EMAIL=you@example.com                    # your Fogline sign-in
export REPO=$ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/fogline-api

# Upsert a DNS record: dns TYPE NAME VALUE
dns() { aws route53 change-resource-record-sets --hosted-zone-id "$ZONE_ID" --change-batch \
  "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$2\",\"Type\":\"$1\",\"TTL\":300,\"ResourceRecords\":[{\"Value\":\"$3\"}]}}]}" >/dev/null; }
```

## 1. Networking

```bash
VPC=$(aws ec2 create-vpc --cidr-block 10.42.0.0/16 --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC --enable-dns-hostnames
IGW=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --vpc-id $VPC --internet-gateway-id $IGW
subnet() { aws ec2 create-subnet --vpc-id $VPC --cidr-block $1 --availability-zone $AWS_REGION$2 --query Subnet.SubnetId --output text; }
PUB1=$(subnet 10.42.1.0/24 a);   PUB2=$(subnet 10.42.2.0/24 b)
PRIV1=$(subnet 10.42.11.0/24 a); PRIV2=$(subnet 10.42.12.0/24 b)
RT=$(aws ec2 create-route-table --vpc-id $VPC --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $RT --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $RT --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $RT --subnet-id $PUB2

# Security groups: CloudFront -> ALB:443, ALB -> task:7340, task -> RDS:5432
CF_PL=$(aws ec2 describe-managed-prefix-lists --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
sg() { aws ec2 create-security-group --vpc-id $VPC --group-name $1 --description "$1" --query GroupId --output text; }
ALB_SG=$(sg fogline-alb); TASK_SG=$(sg fogline-task); DB_SG=$(sg fogline-db)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 7340 --source-group $ALB_SG
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
```

## 2. Certificates (ACM)

CloudFront needs its certificate in `us-east-1`; the ALB needs one in your region.

```bash
CF_CERT=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
ALB_CERT=$(aws acm request-certificate --domain-name $ORIGIN_DOMAIN --validation-method DNS --query CertificateArn --output text)
sleep 15
for c in "us-east-1 $CF_CERT" "$AWS_REGION $ALB_CERT"; do set -- $c
  read -r N V < <(aws acm describe-certificate --region $1 --certificate-arn $2 \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord.[Name,Value]' --output text)
  dns CNAME "$N" "$V"
done
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT
aws acm wait certificate-validated --certificate-arn $ALB_CERT
```

## 3. Database (RDS) and secrets (Secrets Manager)

```bash
DB_PASS=$(openssl rand -hex 24)
aws rds create-db-subnet-group --db-subnet-group-name fogline --db-subnet-group-description fogline --subnet-ids $PRIV1 $PRIV2
aws rds create-db-parameter-group --db-parameter-group-name fogline-pg16 --db-parameter-group-family postgres16 --description fogline
aws rds modify-db-parameter-group --db-parameter-group-name fogline-pg16 \
  --parameters "ParameterName=rds.force_ssl,ParameterValue=0,ApplyMethod=immediate"
aws rds create-db-instance --db-instance-identifier fogline --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.micro --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --master-username fogline --master-user-password "$DB_PASS" --db-name fogline \
  --db-subnet-group-name fogline --vpc-security-group-ids $DB_SG --db-parameter-group-name fogline-pg16 \
  --no-publicly-accessible --backup-retention-period 7
aws rds wait db-instance-available --db-instance-identifier fogline
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier fogline --query 'DBInstances[0].Endpoint.Address' --output text)

SECRET_ARN=$(aws secretsmanager create-secret --name fogline/app --query ARN --output text --secret-string "$(jq -n \
  --arg db "postgres://fogline:$DB_PASS@$DB_HOST:5432/fogline" \
  --arg s "$(openssl rand -hex 32)" \
  --arg pw "$(openssl rand -base64 18)" \
  '{DATABASE_URL:$db, FOGLINE_SECRET:$s, FOGLINE_USER_PASSWORD:$pw}')")
# Your sign-in password (minimum 10 characters; change it in the secret and redeploy to rotate):
aws secretsmanager get-secret-value --secret-id fogline/app --query SecretString --output text | jq -r .FOGLINE_USER_PASSWORD
```

`FOGLINE_SECRET` derives the GSI token. Keep it stable: changing it invalidates the token in your `.cfg`.

## 4. Image (ECR)

```bash
aws ecr create-repository --repository-name fogline-api --image-scanning-configuration scanOnPush=true
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com
docker build --platform linux/amd64 -t $REPO:v1 ./api
docker push $REPO:v1
```

## 5. IAM

The task needs no AWS permissions of its own. The execution role pulls the image, writes logs and reads the one secret.

```bash
aws iam create-role --role-name fogline-exec --assume-role-policy-document '{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}'
aws iam attach-role-policy --role-name fogline-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name fogline-exec --policy-name read-fogline-secret --policy-document \
  "{\"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",\"Resource\":\"$SECRET_ARN\"}]}"
EXEC_ROLE=arn:aws:iam::$ACCOUNT:role/fogline-exec
```

## 6. Load balancer (ALB)

```bash
ALB=$(aws elbv2 create-load-balancer --name fogline --subnets $PUB1 $PUB2 --security-groups $ALB_SG \
  --query 'LoadBalancers[0].LoadBalancerArn' --output text)
TG=$(aws elbv2 create-target-group --name fogline-api --protocol HTTP --port 7340 --vpc-id $VPC --target-type ip \
  --health-check-path /api/health --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 create-listener --load-balancer-arn $ALB --protocol HTTPS --port 443 --certificates CertificateArn=$ALB_CERT \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --default-actions Type=forward,TargetGroupArn=$TG
dns CNAME $ORIGIN_DOMAIN "$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB --query 'LoadBalancers[0].DNSName' --output text)"
```

The live stream sends a keep-alive every 15 s, inside both the ALB idle timeout (60 s) and CloudFront's origin read timeout (60 s below).

## 7. ECS Fargate

```bash
aws ecs create-cluster --cluster-name fogline
aws logs create-log-group --log-group-name /ecs/fogline
cat > taskdef.json <<EOF
{
  "family": "fogline-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "runtimePlatform": {"cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX"},
  "cpu": "256", "memory": "512",
  "executionRoleArn": "$EXEC_ROLE",
  "containerDefinitions": [{
    "name": "api",
    "image": "$REPO:v1",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 7340, "protocol": "tcp"}],
    "environment": [
      {"name": "FOGLINE_BIND", "value": "0.0.0.0"},
      {"name": "FOGLINE_PUBLIC_URL", "value": "https://$DOMAIN"},
      {"name": "FOGLINE_ALLOWED_ORIGINS", "value": "https://$DOMAIN"},
      {"name": "FOGLINE_SECURE_COOKIE", "value": "1"},
      {"name": "FOGLINE_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "FOGLINE_USER_EMAIL", "value": "$EMAIL"}
    ],
    "secrets": [
      {"name": "DATABASE_URL", "valueFrom": "$SECRET_ARN:DATABASE_URL::"},
      {"name": "FOGLINE_SECRET", "valueFrom": "$SECRET_ARN:FOGLINE_SECRET::"},
      {"name": "FOGLINE_USER_PASSWORD", "valueFrom": "$SECRET_ARN:FOGLINE_USER_PASSWORD::"}
    ],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/fogline", "healthcheck"], "interval": 15, "timeout": 5, "retries": 4, "startPeriod": 30},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/fogline", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
EOF
aws ecs register-task-definition --cli-input-json file://taskdef.json
aws ecs create-service --cluster fogline --service-name api --task-definition fogline-api \
  --desired-count 1 --launch-type FARGATE \
  --deployment-configuration "maximumPercent=100,minimumHealthyPercent=0" \
  --network-configuration "awsvpcConfiguration={subnets=[$PUB1,$PUB2],securityGroups=[$TASK_SG],assignPublicIp=ENABLED}" \
  --load-balancers "targetGroupArn=$TG,containerName=api,containerPort=7340"
aws ecs wait services-stable --cluster fogline --services api
```

Why these settings: `FOGLINE_TRUSTED_PROXY_HOPS=2` because CloudFront appends the viewer's address to `X-Forwarded-For` and the ALB appends CloudFront's, so the login throttle sees your real IP. CloudFront sends the ALB's host name as `Host`, so the browser origin is allowed explicitly with `FOGLINE_ALLOWED_ORIGINS` for the CSRF check. Migrations run on start. Demo data (`FOGLINE_SEED`) is off.

## 8. Web build on S3 + CloudFront

```bash
BUCKET=fogline-web-$ACCOUNT
aws s3api create-bucket --bucket $BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION   # omit the flag in us-east-1
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
(cd web && npm ci && npm run build)
aws s3 sync web/dist s3://$BUCKET --delete

OAC=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  Name=fogline-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3 \
  --query OriginAccessControl.Id --output text)

# Single-page app: paths without a file extension serve index.html. (A distribution-wide
# custom error page would also rewrite the API's 404 problem responses, so use a function.)
cat > spa.js <<'EOF'
function handler(event) {
  var r = event.request;
  if (r.uri.indexOf('.') === -1) { r.uri = '/index.html'; }
  return r;
}
EOF
ETAG=$(aws cloudfront create-function --name fogline-spa --function-config Comment=spa,Runtime=cloudfront-js-2.0 \
  --function-code fileb://spa.js --query ETag --output text)
aws cloudfront publish-function --name fogline-spa --if-match $ETAG
SPA_ARN=$(aws cloudfront describe-function --name fogline-spa --stage LIVE --query FunctionSummary.FunctionMetadata.FunctionARN --output text)
```

Response headers policy (security headers on every response, pages and API alike):

```bash
cat > headers.json <<'EOF'
{
  "Name": "fogline-security",
  "SecurityHeadersConfig": {
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": false, "Preload": false},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "no-referrer"},
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"}
  },
  "CustomHeadersConfig": {"Quantity": 3, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=()", "Override": true},
    {"Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true},
    {"Header": "Cross-Origin-Resource-Policy", "Value": "same-origin", "Override": true}
  ]}
}
EOF
HDRS=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file://headers.json \
  --query ResponseHeadersPolicy.Id --output text)
```

Distribution. The managed policy ids are AWS's: `CachingOptimized` 658327ea-f89d-4fab-a63d-7e88639e58f6, `CachingDisabled` 4135ea2d-6df8-44a3-9df3-4b5a84be39ad, `AllViewerExceptHostHeader` b689b0a8-53d0-40ab-baf2-68738e2966ac (forwards cookies, `Origin` and query strings to the API).

```bash
cat > dist.json <<EOF
{
  "CallerReference": "fogline-$(date +%s)",
  "Comment": "Fogline",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "DefaultRootObject": "index.html",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$ORIGIN_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
       "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60, "OriginKeepaliveTimeout": 60}}
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"], "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6",
    "ResponseHeadersPolicyId": "$HDRS",
    "FunctionAssociations": {"Quantity": 1, "Items": [{"FunctionARN": "$SPA_ARN", "EventType": "viewer-request"}]}
  },
  "CacheBehaviors": {"Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only", "Compress": false,
    "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"],
      "CachedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
    "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
    "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac",
    "ResponseHeadersPolicyId": "$HDRS"
  }]}
}
EOF
DIST=$(aws cloudfront create-distribution --distribution-config file://dist.json --query Distribution.Id --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST --query Distribution.DomainName --output text)

# Let only this distribution read the bucket.
aws s3api put-bucket-policy --bucket $BUCKET --policy "{\"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",
  \"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},\"Action\":\"s3:GetObject\",\"Resource\":\"arn:aws:s3:::$BUCKET/*\",
  \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::$ACCOUNT:distribution/$DIST\"}}}]}"

# DNS: alias the domain to CloudFront (Z2FDTNDATAQYW2 is CloudFront's fixed hosted zone id).
aws route53 change-resource-record-sets --hosted-zone-id $ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",
  \"DNSName\":\"$DIST_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST
curl -s https://$DOMAIN/api/health
```

## 9. Point the game at it

Sign in at `https://$DOMAIN` with `$EMAIL` and the password from step 3. In Setup, download the `.cfg`: its `uri` is now `https://$DOMAIN/api/gsi` (from `FOGLINE_PUBLIC_URL`) and it carries your token in `auth.token`. The game posts every packet over HTTPS to that URL; the token in the body is the only credential on that route, so treat the `.cfg` like a password and use **Rotate token** in Setup if it leaks. Copy the file into the `gamestate_integration` folder shown in Setup and keep `-gamestateintegration` in the launch options.

Updating: build and push `$REPO:v2`, change the image in `taskdef.json`, `register-task-definition`, then `aws ecs update-service --cluster fogline --service api --task-definition fogline-api`. For the web: rebuild, `aws s3 sync`, then `aws cloudfront create-invalidation --distribution-id $DIST --paths "/index.html"`.

## 10. Teardown

Deletes everything above, including all match data. Take a snapshot first if you want to keep it (`aws rds create-db-snapshot ...`).

```bash
aws ecs update-service --cluster fogline --service api --desired-count 0
aws ecs delete-service --cluster fogline --service api --force
aws ecs delete-cluster --cluster fogline
aws elbv2 delete-load-balancer --load-balancer-arn $ALB
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB
aws elbv2 delete-target-group --target-group-arn $TG

ETAG=$(aws cloudfront get-distribution-config --id $DIST --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST --query DistributionConfig | jq '.Enabled=false' > dist-off.json
aws cloudfront update-distribution --id $DIST --if-match $ETAG --distribution-config file://dist-off.json
aws cloudfront wait distribution-deployed --id $DIST
aws cloudfront delete-distribution --id $DIST --if-match $(aws cloudfront get-distribution --id $DIST --query ETag --output text)
aws cloudfront delete-function --name fogline-spa --if-match $(aws cloudfront describe-function --name fogline-spa --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $HDRS --if-match $(aws cloudfront get-response-headers-policy --id $HDRS --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC --if-match $(aws cloudfront get-origin-access-control --id $OAC --query ETag --output text)
aws s3 rb s3://$BUCKET --force

aws rds delete-db-instance --db-instance-identifier fogline --skip-final-snapshot --delete-automated-backups
aws rds wait db-instance-deleted --db-instance-identifier fogline
aws rds delete-db-subnet-group --db-subnet-group-name fogline
aws rds delete-db-parameter-group --db-parameter-group-name fogline-pg16
aws secretsmanager delete-secret --secret-id fogline/app --force-delete-without-recovery
aws ecr delete-repository --repository-name fogline-api --force
aws logs delete-log-group --log-group-name /ecs/fogline
aws iam delete-role-policy --role-name fogline-exec --policy-name read-fogline-secret
aws iam detach-role-policy --role-name fogline-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name fogline-exec
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT
aws acm delete-certificate --certificate-arn $ALB_CERT

for g in $TASK_SG $DB_SG $ALB_SG; do aws ec2 delete-security-group --group-id $g; done   # retry if ENIs are still detaching
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $RT
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC
aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC
# Finally remove the DNS records for $DOMAIN, $ORIGIN_DOMAIN and the two ACM validation CNAMEs in Route 53.
```

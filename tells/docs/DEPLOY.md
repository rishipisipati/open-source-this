# Deploying Tells

Tells is a static web app. Nothing a visitor loads is ever sent back: there is no API, no
database, no upload endpoint. Deploying means serving the files in `web/dist` with the right
response headers.

**You need one of the two options below, not both.**

| | A. S3 + CloudFront | B. Container on ECS Fargate |
|---|---|---|
| What runs | Nothing. CloudFront serves files from a private bucket. | The `tells-host` Axum binary (GET/HEAD only) behind an ALB. |
| Headers set by | A CloudFront response headers policy (copied from `crates/host/security-headers.json`) plus S3 object metadata for `Cache-Control` | The host itself, from the same JSON, compiled in |
| Cost / upkeep | Cents a month, nothing to patch | A task running all the time, an ALB, image updates |
| Pick it when | You want the cheapest, simplest public deploy | You want one artifact that works the same on a laptop (`docker compose up`) and in AWS |

Both options must send exactly these headers (source of truth:
`crates/host/security-headers.json`):

```
Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'
Referrer-Policy: no-referrer
X-Content-Type-Options: nosniff
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Resource-Policy: same-origin
Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=(), browsing-topics=()
Cache-Control: no-store                              (HTML and everything outside /assets/)
Cache-Control: public, max-age=31536000, immutable   (/assets/*, content-hashed)
```

After deploying, check them (replace the URL):

```sh
curl -sI https://tells.example.com/ | grep -iE 'content-security|referrer|nosniff|cache-control|cross-origin|permissions'
curl -s -o /dev/null -w '%{http_code}\n' -X POST https://tells.example.com/   # expect 403 (CloudFront) or 405 (host)
```

## Visitor IP addresses and access logs

The app never sees or sends anything about the visitor, but **the infrastructure serving it can
log visitor IP addresses**. CloudFront standard logs, S3 server access logs, ALB access and
connection logs, VPC Flow Logs and AWS WAF logs all record client IPs when they are on. The
commands below leave every one of them off. To check or turn them off later:

| Service | Records IPs when | Turn off |
|---|---|---|
| CloudFront standard logging | `Logging.Enabled` is true in the distribution config | set `"Logging": {"Enabled": false, "IncludeCookies": false, "Bucket": "", "Prefix": ""}` and `aws cloudfront update-distribution` (see A.6), and delete any v2 log delivery: `aws logs delete-delivery --id <id>` |
| CloudFront real-time logs | a real-time log config is attached to a behaviour | remove `RealtimeLogConfigArn` from the behaviour, then `aws cloudfront delete-realtime-log-config --name <name>` |
| S3 server access logging | the bucket has a logging target | `aws s3api put-bucket-logging --bucket "$BUCKET" --bucket-logging-status '{}'` |
| CloudTrail S3 data events | a trail logs data events for the bucket | remove the bucket from the trail's event selectors (`aws cloudtrail put-event-selectors`) |
| ALB access / connection logs | `access_logs.s3.enabled` or `connection_logs.s3.enabled` is true | `aws elbv2 modify-load-balancer-attributes --load-balancer-arn "$ALB_ARN" --attributes Key=access_logs.s3.enabled,Value=false Key=connection_logs.s3.enabled,Value=false` |
| VPC Flow Logs | a flow log is attached to the VPC/subnets/ENIs | `aws ec2 delete-flow-logs --flow-log-ids <id>` |
| AWS WAF | logging configuration on the web ACL | `aws wafv2 delete-logging-configuration --resource-arn <web-acl-arn>` |
| `tells-host` | never: it logs one startup line and no requests | nothing to do |

Your organisation may require some of these logs. If you keep them, say so in your privacy
notice; the app's own claims (PRIVACY.md) are about the app, not your hosting.

## Build the files

```sh
./scripts/build-wasm.sh          # Rust -> wasm -> web/src/wasm/pkg
cd web && npm ci && npm run build  # -> web/dist
```

## A. Static build on S3 + CloudFront

Prerequisites: AWS CLI v2, credentials with S3/CloudFront/ACM rights, `jq`. Set:

```sh
export AWS_REGION=eu-west-1
export BUCKET=tells-static-$(aws sts get-caller-identity --query Account --output text)
export ACCOUNT=$(aws sts get-caller-identity --query Account --output text)
```

### A.1 Private bucket, no logging

```sh
aws s3api create-bucket --bucket "$BUCKET" --region "$AWS_REGION" \
  --create-bucket-configuration LocationConstraint="$AWS_REGION"
aws s3api put-public-access-block --bucket "$BUCKET" --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-ownership-controls --bucket "$BUCKET" \
  --ownership-controls 'Rules=[{ObjectOwnership=BucketOwnerEnforced}]'
aws s3api put-bucket-logging --bucket "$BUCKET" --bucket-logging-status '{}'
```

### A.2 Upload with Cache-Control

Hashed assets are immutable; everything else (index.html and any other root file) is
`no-store`:

```sh
aws s3 sync web/dist/assets "s3://$BUCKET/assets" --delete \
  --cache-control "public, max-age=31536000, immutable"
aws s3 sync web/dist "s3://$BUCKET" --delete --exclude "assets/*" \
  --cache-control "no-store"
```

### A.3 Response headers policy (mirrors security-headers.json)

```sh
cat > rhp.json <<'JSON'
{
  "Name": "tells-security-headers",
  "Comment": "Copied from crates/host/security-headers.json",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {
      "Override": true,
      "ContentSecurityPolicy": "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    },
    "ReferrerPolicy": { "Override": true, "ReferrerPolicy": "no-referrer" },
    "ContentTypeOptions": { "Override": true }
  },
  "CustomHeadersConfig": {
    "Quantity": 3,
    "Items": [
      { "Header": "Cross-Origin-Opener-Policy", "Value": "same-origin", "Override": true },
      { "Header": "Cross-Origin-Resource-Policy", "Value": "same-origin", "Override": true },
      { "Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=(), payment=(), usb=(), browsing-topics=()", "Override": true }
    ]
  }
}
JSON
export RHP_ID=$(aws cloudfront create-response-headers-policy \
  --response-headers-policy-config file://rhp.json --query ResponseHeadersPolicy.Id --output text)
```

`Cache-Control` comes from the S3 object metadata set in A.2, so HTML stays `no-store` and
`/assets/*` stays immutable. If you change `security-headers.json`, update `rhp.json` and run
`aws cloudfront update-response-headers-policy --id "$RHP_ID" --if-match <ETag> --response-headers-policy-config file://rhp.json`.

### A.4 Origin access control and certificate

```sh
export OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  Name=tells-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3 \
  --query OriginAccessControl.Id --output text)

# Optional custom domain: the certificate must be in us-east-1 for CloudFront.
export DOMAIN=tells.example.com
export CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name "$DOMAIN" \
  --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --region us-east-1 --certificate-arn "$CERT_ARN" \
  --query 'Certificate.DomainValidationOptions[0].ResourceRecord'   # add this CNAME to your DNS
aws acm wait certificate-validated --region us-east-1 --certificate-arn "$CERT_ARN"
```

Without a custom domain, drop `Aliases` and use
`"ViewerCertificate": {"CloudFrontDefaultCertificate": true}` below.

### A.5 Distribution (GET/HEAD only, logging off)

Managed cache policies: `CachingDisabled` = `4135ea2d-6df8-44a3-9df3-4b5a84be39ad` (HTML),
`CachingOptimized` = `658327ea-f89d-4fab-a63d-7e88639e58f6` (hashed assets).

```sh
cat > dist.json <<JSON
{
  "CallerReference": "tells-$(date +%s)",
  "Comment": "Tells static app",
  "Enabled": true,
  "DefaultRootObject": "index.html",
  "Aliases": { "Quantity": 1, "Items": ["$DOMAIN"] },
  "Origins": { "Quantity": 1, "Items": [{
    "Id": "s3", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com",
    "OriginAccessControlId": "$OAC_ID",
    "S3OriginConfig": { "OriginAccessIdentity": "" }
  }]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "s3",
    "ViewerProtocolPolicy": "redirect-to-https",
    "AllowedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"],
      "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] } },
    "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
    "ResponseHeadersPolicyId": "$RHP_ID",
    "Compress": true
  },
  "CacheBehaviors": { "Quantity": 1, "Items": [{
    "PathPattern": "/assets/*",
    "TargetOriginId": "s3",
    "ViewerProtocolPolicy": "redirect-to-https",
    "AllowedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"],
      "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] } },
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6",
    "ResponseHeadersPolicyId": "$RHP_ID",
    "Compress": true
  }]},
  "Logging": { "Enabled": false, "IncludeCookies": false, "Bucket": "", "Prefix": "" },
  "ViewerCertificate": { "ACMCertificateArn": "$CERT_ARN", "SSLSupportMethod": "sni-only",
    "MinimumProtocolVersion": "TLSv1.2_2021" },
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100"
}
JSON
read DIST_ID DIST_DOMAIN < <(aws cloudfront create-distribution --distribution-config file://dist.json \
  --query 'Distribution.[Id,DomainName]' --output text)
export DIST_ID DIST_DOMAIN

# Let only this distribution read the bucket.
cat > bucket-policy.json <<JSON
{ "Version": "2012-10-17", "Statement": [{
  "Effect": "Allow", "Principal": { "Service": "cloudfront.amazonaws.com" },
  "Action": "s3:GetObject", "Resource": "arn:aws:s3:::$BUCKET/*",
  "Condition": { "StringEquals": { "AWS:SourceArn": "arn:aws:cloudfront::$ACCOUNT:distribution/$DIST_ID" } }
}]}
JSON
aws s3api put-bucket-policy --bucket "$BUCKET" --policy file://bucket-policy.json
aws cloudfront wait distribution-deployed --id "$DIST_ID"
```

Point your DNS name at `$DIST_DOMAIN` (CNAME, or a Route 53 alias record).

### A.6 Updating and checking logging

```sh
# Redeploy after a build:
aws s3 sync web/dist/assets "s3://$BUCKET/assets" --cache-control "public, max-age=31536000, immutable"
aws s3 sync web/dist "s3://$BUCKET" --delete --exclude "assets/*" --cache-control "no-store"
aws cloudfront create-invalidation --distribution-id "$DIST_ID" --paths "/index.html" "/"

# Confirm logging is off:
aws cloudfront get-distribution-config --id "$DIST_ID" --query 'DistributionConfig.Logging'
aws s3api get-bucket-logging --bucket "$BUCKET"          # empty output = off
```

To turn CloudFront logging off on an existing distribution: fetch the config and ETag with
`get-distribution-config`, set `Logging.Enabled` to `false`, and
`aws cloudfront update-distribution --id "$DIST_ID" --if-match <ETag> --distribution-config file://config.json`.

### A.7 Teardown

```sh
aws cloudfront get-distribution-config --id "$DIST_ID" > cfg.json
ETAG=$(jq -r .ETag cfg.json); jq '.DistributionConfig | .Enabled=false' cfg.json > disabled.json
aws cloudfront update-distribution --id "$DIST_ID" --if-match "$ETAG" --distribution-config file://disabled.json
aws cloudfront wait distribution-deployed --id "$DIST_ID"
aws cloudfront delete-distribution --id "$DIST_ID" \
  --if-match "$(aws cloudfront get-distribution --id "$DIST_ID" --query ETag --output text)"
aws cloudfront delete-response-headers-policy --id "$RHP_ID" \
  --if-match "$(aws cloudfront get-response-headers-policy --id "$RHP_ID" --query ETag --output text)"
aws cloudfront delete-origin-access-control --id "$OAC_ID" \
  --if-match "$(aws cloudfront get-origin-access-control --id "$OAC_ID" --query ETag --output text)"
aws s3 rm "s3://$BUCKET" --recursive && aws s3api delete-bucket --bucket "$BUCKET"
aws acm delete-certificate --region us-east-1 --certificate-arn "$CERT_ARN"
```

## B. Axum container on ECS Fargate

The image (see `Dockerfile`) holds `tells-host` and `web/dist`. The host sets every header
from `security-headers.json`, answers GET/HEAD only (405 otherwise), and logs no requests.
`docker compose up` runs the same image locally on http://localhost:8080.

Prerequisites: AWS CLI v2, Docker, a VPC with two public subnets (ALB) and two subnets for
tasks (public with `assignPublicIp=ENABLED`, or private with a NAT gateway/VPC endpoints for
ECR and S3), and a DNS name.

```sh
export AWS_REGION=eu-west-1
export ACCOUNT=$(aws sts get-caller-identity --query Account --output text)
export VPC_ID=vpc-...   SUBNETS=subnet-aaa,subnet-bbb
export DOMAIN=tells.example.com
export REPO=$ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/tells
```

### B.1 Image in ECR

```sh
aws ecr create-repository --repository-name tells --image-scanning-configuration scanOnPush=true
aws ecr get-login-password | docker login --username AWS --password-stdin "${REPO%/tells}"
docker build -t "$REPO:1" .
docker push "$REPO:1"
```

### B.2 Roles, security groups, certificate

```sh
aws iam create-role --role-name tellsTaskExecution --assume-role-policy-document \
  '{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}'
aws iam attach-role-policy --role-name tellsTaskExecution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy

export ALB_SG=$(aws ec2 create-security-group --group-name tells-alb --description "Tells ALB" \
  --vpc-id "$VPC_ID" --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id "$ALB_SG" --protocol tcp --port 443 --cidr 0.0.0.0/0
aws ec2 authorize-security-group-ingress --group-id "$ALB_SG" --protocol tcp --port 80 --cidr 0.0.0.0/0
export TASK_SG=$(aws ec2 create-security-group --group-name tells-task --description "Tells task" \
  --vpc-id "$VPC_ID" --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id "$TASK_SG" --protocol tcp --port 8080 \
  --source-group "$ALB_SG"

export CERT_ARN=$(aws acm request-certificate --domain-name "$DOMAIN" --validation-method DNS \
  --query CertificateArn --output text)
aws acm describe-certificate --certificate-arn "$CERT_ARN" \
  --query 'Certificate.DomainValidationOptions[0].ResourceRecord'   # add this CNAME to your DNS
aws acm wait certificate-validated --certificate-arn "$CERT_ARN"
```

### B.3 Load balancer (access and connection logs off)

```sh
export ALB_ARN=$(aws elbv2 create-load-balancer --name tells-alb --type application \
  --subnets ${SUBNETS//,/ } --security-groups "$ALB_SG" \
  --query 'LoadBalancers[0].LoadBalancerArn' --output text)
aws elbv2 modify-load-balancer-attributes --load-balancer-arn "$ALB_ARN" --attributes \
  Key=access_logs.s3.enabled,Value=false Key=connection_logs.s3.enabled,Value=false \
  Key=routing.http.drop_invalid_header_fields.enabled,Value=true
export TG_ARN=$(aws elbv2 create-target-group --name tells-tg --protocol HTTP --port 8080 \
  --vpc-id "$VPC_ID" --target-type ip --health-check-path / --health-check-protocol HTTP \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 create-listener --load-balancer-arn "$ALB_ARN" --protocol HTTPS --port 443 \
  --certificates CertificateArn="$CERT_ARN" --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 \
  --default-actions Type=forward,TargetGroupArn="$TG_ARN"
aws elbv2 create-listener --load-balancer-arn "$ALB_ARN" --protocol HTTP --port 80 \
  --default-actions 'Type=redirect,RedirectConfig={Protocol=HTTPS,Port=443,StatusCode=HTTP_301}'
aws elbv2 describe-load-balancers --load-balancer-arns "$ALB_ARN" --query 'LoadBalancers[0].DNSName'
# Point $DOMAIN at that name (CNAME or Route 53 alias).
```

### B.4 Task definition and service

The container logs one startup line and nothing per request. The task below sends that line
to CloudWatch; drop `logConfiguration` if you want no logs at all.

```sh
aws logs create-log-group --log-group-name /ecs/tells
aws logs put-retention-policy --log-group-name /ecs/tells --retention-in-days 7
cat > task.json <<JSON
{
  "family": "tells",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "256", "memory": "512",
  "runtimePlatform": { "cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX" },
  "executionRoleArn": "arn:aws:iam::$ACCOUNT:role/tellsTaskExecution",
  "containerDefinitions": [{
    "name": "tells",
    "image": "$REPO:1",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{ "containerPort": 8080, "protocol": "tcp" }],
    "healthCheck": { "command": ["CMD", "/tells-host", "--health"], "interval": 30, "timeout": 3, "retries": 3, "startPeriod": 5 },
    "linuxParameters": { "capabilities": { "drop": ["ALL"] } },
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/tells", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "tells" } }
  }]
}
JSON
aws ecs register-task-definition --cli-input-json file://task.json
aws ecs create-cluster --cluster-name tells
aws ecs create-service --cluster tells --service-name tells --task-definition tells \
  --desired-count 1 --launch-type FARGATE \
  --network-configuration "awsvpcConfiguration={subnets=[$SUBNETS],securityGroups=[$TASK_SG],assignPublicIp=ENABLED}" \
  --load-balancers targetGroupArn="$TG_ARN",containerName=tells,containerPort=8080
aws ecs wait services-stable --cluster tells --services tells
```

Update: build and push `$REPO:2`, register a task definition with the new image, then
`aws ecs update-service --cluster tells --service tells --task-definition tells`.

### B.5 Teardown

```sh
aws ecs update-service --cluster tells --service tells --desired-count 0
aws ecs delete-service --cluster tells --service tells --force
aws ecs delete-cluster --cluster tells
for arn in $(aws elbv2 describe-listeners --load-balancer-arn "$ALB_ARN" --query 'Listeners[].ListenerArn' --output text); do
  aws elbv2 delete-listener --listener-arn "$arn"; done
aws elbv2 delete-load-balancer --load-balancer-arn "$ALB_ARN"
aws elbv2 wait load-balancers-deleted --load-balancer-arns "$ALB_ARN"
aws elbv2 delete-target-group --target-group-arn "$TG_ARN"
aws ec2 delete-security-group --group-id "$TASK_SG"
aws ec2 delete-security-group --group-id "$ALB_SG"
aws ecr delete-repository --repository-name tells --force
aws logs delete-log-group --log-group-name /ecs/tells
aws acm delete-certificate --certificate-arn "$CERT_ARN"
aws iam detach-role-policy --role-name tellsTaskExecution \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name tellsTaskExecution
```

## What was not verified

These commands were written against the AWS CLI v2 reference and were not run from the build
sandbox (no AWS account there). The Docker image was not built in the sandbox either (no
Docker daemon); `docker compose config` validates. Run the header check above after any deploy.

# Deploying Coffer on AWS

Target architecture (one region, one API task, as the ADR assumes):

```
Browser ──HTTPS──> CloudFront (coffer.example.com, ACM us-east-1, response-headers policy)
                     ├── default  -> S3 bucket "web" (SPA build, private, Origin Access Control)
                     └── /api/*   -> ALB (alb.coffer.example.com, ACM regional) -> ECS Fargate task :8080
                                                                                  ├── RDS Postgres 16 (private, TLS verify-full)
                                                                                  ├── S3 bucket "content" (the governed bytes, `s3` feature)
                                                                                  └── Secrets Manager (DATABASE_URL)
```

The browser sees one origin, so `COFFER_PUBLIC_ORIGIN=https://coffer.example.com` and the CSRF origin check, cookies
(`Secure` turns on for https) and share-link URLs all line up. CloudFront appends to `X-Forwarded-For` and the ALB
appends the CloudFront address, so the API takes the client IP 2 hops from the right: `COFFER_TRUSTED_PROXY_HOPS=2`.

All commands use AWS CLI v2. Replace the values in the first block; everything else is copy-paste.

## 0. Variables

```bash
export AWS_REGION=eu-west-1
export ACCOUNT=$(aws sts get-caller-identity --query Account --output text)
export DOMAIN=coffer.example.com              # what users type
export ALB_DOMAIN=alb.coffer.example.com      # CloudFront -> ALB origin name (needs a DNS record you control)
export HOSTED_ZONE_ID=Z0000000000000000000    # Route 53 zone for example.com
export CONTENT_BUCKET=coffer-content-$ACCOUNT
export WEB_BUCKET=coffer-web-$ACCOUNT
export DB_PASSWORD=$(openssl rand -base64 30 | tr -d '/+=' | cut -c1-32)
```

## 1. Network: VPC, subnets, gateways, security groups

```bash
VPC=$(aws ec2 create-vpc --cidr-block 10.40.0.0/16 --query Vpc.VpcId --output text)
aws ec2 modify-vpc-attribute --vpc-id $VPC --enable-dns-hostnames
AZ1=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[0].ZoneName' --output text)
AZ2=$(aws ec2 describe-availability-zones --query 'AvailabilityZones[1].ZoneName' --output text)
PUB1=$(aws ec2 create-subnet --vpc-id $VPC --cidr-block 10.40.0.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PUB2=$(aws ec2 create-subnet --vpc-id $VPC --cidr-block 10.40.1.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)
PRIV1=$(aws ec2 create-subnet --vpc-id $VPC --cidr-block 10.40.10.0/24 --availability-zone $AZ1 --query Subnet.SubnetId --output text)
PRIV2=$(aws ec2 create-subnet --vpc-id $VPC --cidr-block 10.40.11.0/24 --availability-zone $AZ2 --query Subnet.SubnetId --output text)

IGW=$(aws ec2 create-internet-gateway --query InternetGateway.InternetGatewayId --output text)
aws ec2 attach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC
RT_PUB=$(aws ec2 create-route-table --vpc-id $VPC --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $RT_PUB --destination-cidr-block 0.0.0.0/0 --gateway-id $IGW
aws ec2 associate-route-table --route-table-id $RT_PUB --subnet-id $PUB1
aws ec2 associate-route-table --route-table-id $RT_PUB --subnet-id $PUB2

# Private subnets reach ECR, Secrets Manager and CloudWatch through one NAT gateway (S3 via a free gateway endpoint).
EIP=$(aws ec2 allocate-address --domain vpc --query AllocationId --output text)
NAT=$(aws ec2 create-nat-gateway --subnet-id $PUB1 --allocation-id $EIP --query NatGateway.NatGatewayId --output text)
aws ec2 wait nat-gateway-available --nat-gateway-ids $NAT
RT_PRIV=$(aws ec2 create-route-table --vpc-id $VPC --query RouteTable.RouteTableId --output text)
aws ec2 create-route --route-table-id $RT_PRIV --destination-cidr-block 0.0.0.0/0 --nat-gateway-id $NAT
aws ec2 associate-route-table --route-table-id $RT_PRIV --subnet-id $PRIV1
aws ec2 associate-route-table --route-table-id $RT_PRIV --subnet-id $PRIV2
S3_VPCE=$(aws ec2 create-vpc-endpoint --vpc-id $VPC --service-name com.amazonaws.$AWS_REGION.s3 \
  --route-table-ids $RT_PRIV --query VpcEndpoint.VpcEndpointId --output text)

# Security groups: ALB only from CloudFront, API only from the ALB, DB only from the API.
CF_PL=$(aws ec2 describe-managed-prefix-lists --filters Name=prefix-list-name,Values=com.amazonaws.global.cloudfront.origin-facing \
  --query 'PrefixLists[0].PrefixListId' --output text)
SG_ALB=$(aws ec2 create-security-group --group-name coffer-alb --description "Coffer ALB" --vpc-id $VPC --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_ALB \
  --ip-permissions "IpProtocol=tcp,FromPort=443,ToPort=443,PrefixListIds=[{PrefixListId=$CF_PL}]"
SG_API=$(aws ec2 create-security-group --group-name coffer-api --description "Coffer API tasks" --vpc-id $VPC --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_API --protocol tcp --port 8080 --source-group $SG_ALB
SG_DB=$(aws ec2 create-security-group --group-name coffer-db --description "Coffer Postgres" --vpc-id $VPC --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $SG_DB --protocol tcp --port 5432 --source-group $SG_API
```

## 2. RDS Postgres 16

```bash
aws rds create-db-subnet-group --db-subnet-group-name coffer --db-subnet-group-description "Coffer" \
  --subnet-ids $PRIV1 $PRIV2
aws rds create-db-instance --db-instance-identifier coffer --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.small --allocated-storage 20 --storage-type gp3 --storage-encrypted \
  --master-username coffer --master-user-password "$DB_PASSWORD" --db-name coffer \
  --db-subnet-group-name coffer --vpc-security-group-ids $SG_DB --no-publicly-accessible \
  --backup-retention-period 7 --deletion-protection --ca-certificate-identifier rds-ca-rsa2048-g1
aws rds wait db-instance-available --db-instance-identifier coffer
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier coffer --query 'DBInstances[0].Endpoint.Address' --output text)
```

To force TLS on the server side too, create a parameter group with `rds.force_ssl=1` and attach it. The API image
ships the RDS CA bundle at `/etc/coffer/rds-global-bundle.pem`, so the URL below verifies the server certificate.

## 3. Secrets Manager

```bash
SECRET_ARN=$(aws secretsmanager create-secret --name coffer/database-url \
  --secret-string "postgres://coffer:${DB_PASSWORD}@${DB_HOST}:5432/coffer?sslmode=verify-full&sslrootcert=/etc/coffer/rds-global-bundle.pem" \
  --query ARN --output text)
unset DB_PASSWORD
```

## 4. S3 bucket for content (the governed bytes)

```bash
aws s3api create-bucket --bucket $CONTENT_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $CONTENT_BUCKET \
  --public-access-block-configuration BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3api put-bucket-encryption --bucket $CONTENT_BUCKET \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"},"BucketKeyEnabled":true}]}'
aws s3api put-bucket-ownership-controls --bucket $CONTENT_BUCKET --ownership-controls 'Rules=[{ObjectOwnership=BucketOwnerEnforced}]'
aws s3api put-bucket-versioning --bucket $CONTENT_BUCKET --versioning-configuration Status=Enabled
# Only TLS access, and only through our VPC endpoint (plus the account root for break-glass).
aws s3api put-bucket-policy --bucket $CONTENT_BUCKET --policy "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [
    {\"Sid\": \"TlsOnly\", \"Effect\": \"Deny\", \"Principal\": \"*\", \"Action\": \"s3:*\",
     \"Resource\": [\"arn:aws:s3:::$CONTENT_BUCKET\", \"arn:aws:s3:::$CONTENT_BUCKET/*\"],
     \"Condition\": {\"Bool\": {\"aws:SecureTransport\": \"false\"}}}
  ]}"
```

Coffer indexes the bucket in place: point it at an existing bucket instead if the content already lives there.

## 5. IAM: execution role and least-privilege task role

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"ecs-tasks.amazonaws.com"},"Action":"sts:AssumeRole"}]}
JSON
# Execution role: pull from ECR, write logs, read only our secret.
aws iam create-role --role-name coffer-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name coffer-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name coffer-exec --policy-name read-db-secret --policy-document "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",\"Resource\":\"$SECRET_ARN\"}]}"

# Task role: the API process. Only the content prefix of the content bucket; no delete of the bucket itself,
# no ACL or policy changes. (Rename on S3 is copy + delete, so Put/Get/Delete object are all needed.)
aws iam create-role --role-name coffer-task --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam put-role-policy --role-name coffer-task --policy-name content-bucket --policy-document "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[
    {\"Effect\":\"Allow\",\"Action\":\"s3:ListBucket\",\"Resource\":\"arn:aws:s3:::$CONTENT_BUCKET\",
     \"Condition\":{\"StringLike\":{\"s3:prefix\":[\"content/\",\"content/*\"]}}},
    {\"Effect\":\"Allow\",\"Action\":[\"s3:GetObject\",\"s3:PutObject\",\"s3:DeleteObject\"],
     \"Resource\":\"arn:aws:s3:::$CONTENT_BUCKET/content/*\"}
  ]}"
```

## 6. ECR and the API image (built with the `s3` feature)

```bash
aws ecr create-repository --repository-name coffer-api --image-scanning-configuration scanOnPush=true \
  --encryption-configuration encryptionType=AES256
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com
docker build --build-arg FEATURES=s3 -t $ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/coffer-api:1.0.0 api/
docker push $ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/coffer-api:1.0.0
```

## 7. Certificates (ACM)

```bash
# Regional certificate for the ALB origin name.
ALB_CERT=$(aws acm request-certificate --domain-name $ALB_DOMAIN --validation-method DNS --query CertificateArn --output text)
# CloudFront certificates must live in us-east-1.
CF_CERT=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
# Create the DNS validation records shown by:
aws acm describe-certificate --certificate-arn $ALB_CERT --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
aws acm describe-certificate --region us-east-1 --certificate-arn $CF_CERT --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# (add each as a CNAME in Route 53 with `aws route53 change-resource-record-sets`), then:
aws acm wait certificate-validated --certificate-arn $ALB_CERT
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT
```

## 8. ALB, target group, health check

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name coffer --type application --scheme internet-facing \
  --subnets $PUB1 $PUB2 --security-groups $SG_ALB --query 'LoadBalancers[0].LoadBalancerArn' --output text)
TG_ARN=$(aws elbv2 create-target-group --name coffer-api --protocol HTTP --port 8080 --vpc-id $VPC --target-type ip \
  --health-check-path /api/meta --health-check-interval-seconds 15 --healthy-threshold-count 2 \
  --unhealthy-threshold-count 3 --matcher HttpCode=200 --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 modify-target-group-attributes --target-group-arn $TG_ARN --attributes Key=deregistration_delay.timeout_seconds,Value=30
aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 --certificates CertificateArn=$ALB_CERT \
  --default-actions Type=forward,TargetGroupArn=$TG_ARN
aws elbv2 modify-load-balancer-attributes --load-balancer-arn $ALB_ARN \
  --attributes Key=routing.http.drop_invalid_header_fields.enabled,Value=true Key=idle_timeout.timeout_seconds,Value=120
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$ALB_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",
  \"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":true}}}]}"
```

## 9. ECS Fargate: cluster, task definition, service

```bash
aws ecs create-cluster --cluster-name coffer
aws logs create-log-group --log-group-name /coffer/api
aws logs put-retention-policy --log-group-name /coffer/api --retention-in-days 30

cat > /tmp/taskdef.json <<JSON
{
  "family": "coffer-api",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "1024", "memory": "2048",
  "runtimePlatform": {"cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX"},
  "executionRoleArn": "arn:aws:iam::$ACCOUNT:role/coffer-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT:role/coffer-task",
  "containerDefinitions": [{
    "name": "api",
    "image": "$ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/coffer-api:1.0.0",
    "essential": true,
    "readonlyRootFilesystem": true,
    "portMappings": [{"containerPort": 8080, "protocol": "tcp"}],
    "environment": [
      {"name": "COFFER_BIND", "value": "0.0.0.0:8080"},
      {"name": "COFFER_PUBLIC_ORIGIN", "value": "https://$DOMAIN"},
      {"name": "COFFER_TRUSTED_PROXY_HOPS", "value": "2"},
      {"name": "COFFER_SOURCES", "value": "Content=s3://$CONTENT_BUCKET/content"},
      {"name": "AWS_REGION", "value": "$AWS_REGION"},
      {"name": "RUST_LOG", "value": "info,tower_http=info,sqlx=warn"}
    ],
    "secrets": [{"name": "DATABASE_URL", "valueFrom": "$SECRET_ARN"}],
    "healthCheck": {"command": ["CMD", "/usr/local/bin/coffer-api", "--healthcheck"],
                    "interval": 15, "timeout": 5, "retries": 3, "startPeriod": 60},
    "logConfiguration": {"logDriver": "awslogs", "options": {
      "awslogs-group": "/coffer/api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api"}}
  }]
}
JSON
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json

# Exactly one task: rate-limit counters and the agent token bucket live in process (ADR section 1).
aws ecs create-service --cluster coffer --service-name coffer-api --task-definition coffer-api \
  --desired-count 1 --launch-type FARGATE --platform-version LATEST \
  --deployment-configuration "minimumHealthyPercent=0,maximumPercent=100,deploymentCircuitBreaker={enable=true,rollback=true}" \
  --network-configuration "awsvpcConfiguration={subnets=[$PRIV1,$PRIV2],securityGroups=[$SG_API],assignPublicIp=DISABLED}" \
  --load-balancers "targetGroupArn=$TG_ARN,containerName=api,containerPort=8080" \
  --health-check-grace-period-seconds 60
aws ecs wait services-stable --cluster coffer --services coffer-api
```

Migrations run at startup. Do not set `COFFER_SEED` in production (the demo seed also needs a local source; run
the demo with docker compose instead).

First admin (production has no seed): from a one-off task or bastion with `psql`, insert a `principals` row
(kind `user`) and a `users` row with `is_admin = true` and `password_hash` set to an argon2id PHC string of a
password of at least 12 characters, for example `printf '%s' "$PW" | argon2 "$(openssl rand -hex 16)" -id -m 15 -t 2 -p 1 -e`.
Then grant that user `manager` on the source root folder (`grants` row), as the seed does for the demo admin.

## 10. Web: S3 bucket + CloudFront with a response-headers policy

```bash
(cd web && npm ci && npm run build)
aws s3api create-bucket --bucket $WEB_BUCKET --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $WEB_BUCKET \
  --public-access-block-configuration BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
aws s3 sync web/dist s3://$WEB_BUCKET/ --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$WEB_BUCKET/index.html --cache-control "no-cache"

OAC=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=coffer-web,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query OriginAccessControl.Id --output text)

cat > /tmp/headers.json <<'JSON'
{
  "Name": "coffer-security-headers",
  "SecurityHeadersConfig": {
    "ContentSecurityPolicy": {"Override": true, "ContentSecurityPolicy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"},
    "ContentTypeOptions": {"Override": true},
    "FrameOptions": {"Override": true, "FrameOption": "DENY"},
    "ReferrerPolicy": {"Override": true, "ReferrerPolicy": "same-origin"},
    "StrictTransportSecurity": {"Override": true, "AccessControlMaxAgeSec": 31536000, "IncludeSubdomains": true},
    "XSSProtection": {"Override": true, "Protection": false}
  },
  "CustomHeadersConfig": {"Quantity": 1, "Items": [
    {"Header": "Permissions-Policy", "Value": "camera=(), microphone=(), geolocation=()", "Override": true}]}
}
JSON
RHP=$(aws cloudfront create-response-headers-policy --response-headers-policy-config file:///tmp/headers.json \
  --query ResponseHeadersPolicy.Id --output text)
# Managed policies: CachingOptimized, CachingDisabled, AllViewerExceptHostHeader.
CACHE_OPT=658327ea-f89d-4fab-a63d-7e88639e58f6
CACHE_OFF=4135ea2d-6df8-44a3-9df3-4b5a84be39ad
ALL_VIEWER=b689b0a8-53d0-40ab-baf2-68738e2966ac

cat > /tmp/cf.json <<JSON
{
  "CallerReference": "coffer-$(date +%s)",
  "Aliases": {"Quantity": 1, "Items": ["$DOMAIN"]},
  "DefaultRootObject": "index.html",
  "Comment": "Coffer",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "ViewerCertificate": {"ACMCertificateArn": "$CF_CERT", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021"},
  "Origins": {"Quantity": 2, "Items": [
    {"Id": "web", "DomainName": "$WEB_BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC",
     "S3OriginConfig": {"OriginAccessIdentity": ""}},
    {"Id": "api", "DomainName": "$ALB_DOMAIN",
     "CustomOriginConfig": {"HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
                            "OriginSslProtocols": {"Quantity": 1, "Items": ["TLSv1.2"]}, "OriginReadTimeout": 60}}
  ]},
  "DefaultCacheBehavior": {"TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https",
    "CachePolicyId": "$CACHE_OPT", "ResponseHeadersPolicyId": "$RHP", "Compress": true,
    "AllowedMethods": {"Quantity": 2, "Items": ["GET", "HEAD"]}},
  "CacheBehaviors": {"Quantity": 1, "Items": [
    {"PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only",
     "CachePolicyId": "$CACHE_OFF", "OriginRequestPolicyId": "$ALL_VIEWER", "ResponseHeadersPolicyId": "$RHP",
     "Compress": true,
     "AllowedMethods": {"Quantity": 7, "Items": ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"]}}
  ]},
  "CustomErrorResponses": {"Quantity": 1, "Items": [
    {"ErrorCode": 403, "ResponsePagePath": "/index.html", "ResponseCode": "200", "ErrorCachingMinTTL": 0}]}
}
JSON
DIST=$(aws cloudfront create-distribution --distribution-config file:///tmp/cf.json --query Distribution.Id --output text)
CF_DOMAIN=$(aws cloudfront get-distribution --id $DIST --query Distribution.DomainName --output text)

# Let only this distribution read the web bucket.
aws s3api put-bucket-policy --bucket $WEB_BUCKET --policy "{
  \"Version\":\"2012-10-17\",
  \"Statement\":[{\"Effect\":\"Allow\",\"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},
    \"Action\":\"s3:GetObject\",\"Resource\":\"arn:aws:s3:::$WEB_BUCKET/*\",
    \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::$ACCOUNT:distribution/$DIST\"}}}]}"

aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",
  \"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",
  \"DNSName\":\"$CF_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST
```

The `403 -> /index.html` error response serves the SPA for deep links (S3 returns 403 for missing keys behind OAC).
It also applies to `/api/*` 403 problems, so if the UI needs API 403 bodies through CloudFront, replace it with a
CloudFront Function on the default behavior that rewrites extension-less paths to `/index.html`.

## 11. Verify

```bash
curl -s https://$DOMAIN/api/meta                  # {"version":"1.0.0","public_origin":"https://coffer.example.com",...}
curl -sI https://$DOMAIN/ | grep -i -E 'content-security-policy|x-content-type-options|strict-transport'
aws elbv2 describe-target-health --target-group-arn $TG_ARN --query 'TargetHealthDescriptions[].TargetHealth.State'
# Index the content bucket: sign in as an admin, Policy -> Sources -> Scan now (or POST /api/sources/{id}/scan).
```

Agent token API from an LLM / MCP client: `curl -s https://$DOMAIN/api/agent-api/search -H "Authorization: Bearer cfr_..." -H 'content-type: application/json' -d '{"query":"renewal pricing"}'`.

## 12. Updating

```bash
docker build --build-arg FEATURES=s3 -t $ACCOUNT.dkr.ecr.$AWS_REGION.amazonaws.com/coffer-api:1.0.1 api/ && docker push $_
# edit "image" in /tmp/taskdef.json, then:
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json
aws ecs update-service --cluster coffer --service coffer-api --task-definition coffer-api
aws s3 sync web/dist s3://$WEB_BUCKET/ --delete && aws cloudfront create-invalidation --distribution-id $DIST --paths '/index.html'
```

## 13. Teardown (reverse order)

```bash
aws ecs update-service --cluster coffer --service coffer-api --desired-count 0
aws ecs delete-service --cluster coffer --service coffer-api --force
aws ecs wait services-inactive --cluster coffer --services coffer-api
aws ecs delete-cluster --cluster coffer
for td in $(aws ecs list-task-definitions --family-prefix coffer-api --query 'taskDefinitionArns[]' --output text); do
  aws ecs deregister-task-definition --task-definition $td >/dev/null; done

aws cloudfront get-distribution-config --id $DIST > /tmp/dist.json
ETAG=$(jq -r .ETag /tmp/dist.json); jq '.DistributionConfig.Enabled=false | .DistributionConfig' /tmp/dist.json > /tmp/dist-off.json
aws cloudfront update-distribution --id $DIST --if-match $ETAG --distribution-config file:///tmp/dist-off.json
aws cloudfront wait distribution-deployed --id $DIST
aws cloudfront delete-distribution --id $DIST --if-match $(aws cloudfront get-distribution --id $DIST --query ETag --output text)
aws cloudfront delete-response-headers-policy --id $RHP --if-match $(aws cloudfront get-response-headers-policy --id $RHP --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC --if-match $(aws cloudfront get-origin-access-control --id $OAC --query ETag --output text)

LISTENER=$(aws elbv2 describe-listeners --load-balancer-arn $ALB_ARN --query 'Listeners[0].ListenerArn' --output text)
aws elbv2 delete-listener --listener-arn $LISTENER
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN

aws rds modify-db-instance --db-instance-identifier coffer --no-deletion-protection --apply-immediately
aws rds delete-db-instance --db-instance-identifier coffer --final-db-snapshot-identifier coffer-final-$(date +%Y%m%d)
aws rds wait db-instance-deleted --db-instance-identifier coffer
aws rds delete-db-subnet-group --db-subnet-group-name coffer
aws secretsmanager delete-secret --secret-id coffer/database-url --recovery-window-in-days 7

aws s3 rb s3://$WEB_BUCKET --force
# The content bucket holds customer data: empty and delete it only on purpose (versioned: delete all versions).
# aws s3api delete-objects ... ; aws s3 rb s3://$CONTENT_BUCKET
aws ecr delete-repository --repository-name coffer-api --force
aws logs delete-log-group --log-group-name /coffer/api
aws iam delete-role-policy --role-name coffer-task --policy-name content-bucket && aws iam delete-role --role-name coffer-task
aws iam delete-role-policy --role-name coffer-exec --policy-name read-db-secret
aws iam detach-role-policy --role-name coffer-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name coffer-exec
aws acm delete-certificate --certificate-arn $ALB_CERT
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT

aws ec2 delete-vpc-endpoints --vpc-endpoint-ids $S3_VPCE
aws ec2 delete-nat-gateway --nat-gateway-id $NAT && aws ec2 wait nat-gateway-deleted --nat-gateway-ids $NAT
aws ec2 release-address --allocation-id $EIP
for sg in $SG_DB $SG_API $SG_ALB; do aws ec2 delete-security-group --group-id $sg; done
for s in $PUB1 $PUB2 $PRIV1 $PRIV2; do aws ec2 delete-subnet --subnet-id $s; done
aws ec2 delete-route-table --route-table-id $RT_PUB && aws ec2 delete-route-table --route-table-id $RT_PRIV
aws ec2 detach-internet-gateway --internet-gateway-id $IGW --vpc-id $VPC && aws ec2 delete-internet-gateway --internet-gateway-id $IGW
aws ec2 delete-vpc --vpc-id $VPC
# Finally remove the Route 53 records for $DOMAIN, $ALB_DOMAIN and the ACM validation CNAMEs.
```

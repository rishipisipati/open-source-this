# Deploying Shiftloom on AWS

Shiftloom has two deployable pieces:

| Piece | What it is | AWS target in this guide |
|---|---|---|
| **web** | Static files from `web/dist` | S3 (private) + CloudFront, HTTPS via ACM |
| **api** | Rust/Axum container, SQLite by default | ECR + ECS Fargate behind an ALB, data on EFS |

CloudFront serves the app and forwards `/api/*` to the ALB, so the browser talks to a single origin
(no CORS). Each piece can be deployed and updated on its own. An App Runner alternative for the API
is at the end.

> The API uses SQLite. Run **exactly one** task and keep the database on EFS. That is plenty for a
> single store or a small chain. Moving to RDS Postgres means switching the sqlx driver; see "Scaling
> past one task".

## 0. Prerequisites

```bash
aws --version            # AWS CLI v2
docker --version
export AWS_REGION=us-east-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=shiftloom
export DOMAIN=schedule.example.com      # your domain, hosted in Route 53
export HOSTED_ZONE_ID=Z0123456789ABCDEFG
```

Use the default VPC for a quick start, or substitute your own VPC and subnet IDs:

```bash
export VPC_ID=$(aws ec2 describe-vpcs --filters Name=isDefault,Values=true --query 'Vpcs[0].VpcId' --output text)
export SUBNETS=$(aws ec2 describe-subnets --filters Name=vpc-id,Values=$VPC_ID --query 'Subnets[0:2].SubnetId' --output text | tr '\t' ',')
export SUBNET_A=${SUBNETS%%,*}; export SUBNET_B=${SUBNETS##*,}
```

---

## 1. API: container image in ECR

```bash
aws ecr create-repository --repository-name $APP-api --image-scanning-configuration scanOnPush=true
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com

docker build --platform linux/amd64 -t $APP-api ./server
docker tag $APP-api:latest $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:latest
docker push $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:latest
```

## 2. API: networking and security groups

```bash
# ALB: HTTP/HTTPS from anywhere (CloudFront reaches it over the internet)
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "Shiftloom ALB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG --protocol tcp --port 443 --cidr 0.0.0.0/0

# Task: 8080 only from the ALB
TASK_SG=$(aws ec2 create-security-group --group-name $APP-task --description "Shiftloom API tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 8080 --source-group $ALB_SG

# EFS: NFS only from the task
EFS_SG=$(aws ec2 create-security-group --group-name $APP-efs --description "Shiftloom EFS" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $EFS_SG --protocol tcp --port 2049 --source-group $TASK_SG
```

To lock the ALB to CloudFront only, replace the `0.0.0.0/0` rule with the managed prefix list
`com.amazonaws.global.cloudfront.origin-facing` (`--ip-permissions` with `PrefixListIds`).

## 3. API: persistent storage on EFS

```bash
EFS_ID=$(aws efs create-file-system --encrypted --tags Key=Name,Value=$APP-data --query FileSystemId --output text)
aws efs create-mount-target --file-system-id $EFS_ID --subnet-id $SUBNET_A --security-groups $EFS_SG
aws efs create-mount-target --file-system-id $EFS_ID --subnet-id $SUBNET_B --security-groups $EFS_SG

# Access point owned by the container's non-root user (uid 10001)
AP_ID=$(aws efs create-access-point --file-system-id $EFS_ID \
  --posix-user Uid=10001,Gid=10001 \
  --root-directory 'Path=/shiftloom,CreationInfo={OwnerUid=10001,OwnerGid=10001,Permissions=750}' \
  --query AccessPointId --output text)
```

## 4. API: IAM roles

```bash
cat > /tmp/ecs-trust.json <<'JSON'
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow", "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }] }
JSON

# Execution role: pull from ECR, write logs, read secrets
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy

# Task role: mount EFS through the access point
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
cat > /tmp/efs-policy.json <<JSON
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow",
  "Action": ["elasticfilesystem:ClientMount", "elasticfilesystem:ClientWrite"],
  "Resource": "arn:aws:elasticfilesystem:$AWS_REGION:$ACCOUNT_ID:file-system/$EFS_ID",
  "Condition": { "StringEquals": { "elasticfilesystem:AccessPointArn": "arn:aws:elasticfilesystem:$AWS_REGION:$ACCOUNT_ID:access-point/$AP_ID" } } }] }
JSON
aws iam put-role-policy --role-name $APP-task --policy-name efs --policy-document file:///tmp/efs-policy.json
```

**Secrets.** The SQLite build needs none. If you move to Postgres, store the URL in Secrets Manager
and reference it from the task definition instead of an environment variable:

```bash
aws secretsmanager create-secret --name $APP/database-url --secret-string 'postgres://user:pass@host:5432/shiftloom'
aws iam put-role-policy --role-name $APP-exec --policy-name secrets --policy-document "{\"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",\"Action\":\"secretsmanager:GetSecretValue\",\"Resource\":\"arn:aws:secretsmanager:$AWS_REGION:$ACCOUNT_ID:secret:$APP/*\"}]}"
# in the container definition: "secrets": [{ "name": "DATABASE_URL", "valueFrom": "<secret ARN>" }]
```

## 5. API: ECS cluster, task definition, logs

```bash
aws ecs create-cluster --cluster-name $APP
aws logs create-log-group --log-group-name /ecs/$APP-api

cat > /tmp/taskdef.json <<JSON
{
  "family": "$APP-api",
  "requiresCompatibilities": ["FARGATE"],
  "networkMode": "awsvpc",
  "cpu": "256", "memory": "512",
  "runtimePlatform": { "cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX" },
  "executionRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task",
  "volumes": [{ "name": "data", "efsVolumeConfiguration": {
    "fileSystemId": "$EFS_ID", "transitEncryption": "ENABLED",
    "authorizationConfig": { "accessPointId": "$AP_ID", "iam": "ENABLED" } } }],
  "containerDefinitions": [{
    "name": "api",
    "image": "$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:latest",
    "essential": true,
    "portMappings": [{ "containerPort": 8080, "protocol": "tcp" }],
    "environment": [
      { "name": "DATABASE_URL", "value": "sqlite:///data/shiftloom.db" },
      { "name": "BIND_ADDR", "value": "0.0.0.0:8080" },
      { "name": "RUST_LOG", "value": "shiftloom_server=info,tower_http=info" }
    ],
    "mountPoints": [{ "sourceVolume": "data", "containerPath": "/data" }],
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-api", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "api" } }
  }]
}
JSON
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json
```

## 6. API: HTTPS load balancer

```bash
# Certificate for the ALB's own name (api origin), validated through Route 53
export API_DOMAIN=api.$DOMAIN
CERT_ALB=$(aws acm request-certificate --domain-name $API_DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --certificate-arn $CERT_ALB --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# create that CNAME in Route 53, then:
aws acm wait certificate-validated --certificate-arn $CERT_ALB

ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --subnets $SUBNET_A $SUBNET_B --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
TG_ARN=$(aws elbv2 create-target-group --name $APP-api --protocol HTTP --port 8080 --vpc-id $VPC_ID --target-type ip \
  --health-check-path /api/health --query 'TargetGroups[0].TargetGroupArn' --output text)
aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 --certificates CertificateArn=$CERT_ALB \
  --default-actions Type=forward,TargetGroupArn=$TG_ARN

ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
ALB_ZONE=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].CanonicalHostedZoneId' --output text)
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$API_DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"$ALB_ZONE\",\"DNSName\":\"$ALB_DNS\",\"EvaluateTargetHealth\":false}}}]}"
```

## 7. API: run the service

```bash
aws ecs create-service --cluster $APP --service-name $APP-api --task-definition $APP-api \
  --desired-count 1 --launch-type FARGATE \
  --deployment-configuration "maximumPercent=100,minimumHealthyPercent=0" \
  --network-configuration "awsvpcConfiguration={subnets=[$SUBNET_A,$SUBNET_B],securityGroups=[$TASK_SG],assignPublicIp=ENABLED}" \
  --load-balancers targetGroupArn=$TG_ARN,containerName=api,containerPort=8080

aws ecs wait services-stable --cluster $APP --services $APP-api
curl https://$API_DOMAIN/api/health      # {"ok":true}
```

`maximumPercent=100` makes deploys stop the old task before starting the new one, so two processes
never write the SQLite file at once. In private subnets, set `assignPublicIp=DISABLED` and add a NAT
gateway or VPC endpoints for ECR, CloudWatch Logs and EFS.

**Updating the API:** build and push a new image, then
`aws ecs update-service --cluster $APP --service $APP-api --force-new-deployment`.

---

## 8. Web: S3 bucket (private)

```bash
cd web && npm ci && npm run build && cd ..
export BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $BUCKET   # outside us-east-1 add: --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true

# hashed assets cache forever, index.html never
aws s3 sync web/dist s3://$BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$BUCKET/index.html --cache-control "no-cache"
```

## 9. Web: certificate and CloudFront

CloudFront certificates must live in **us-east-1**:

```bash
CERT_CF=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --region us-east-1 --certificate-arn $CERT_CF --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# add the CNAME in Route 53, then
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CERT_CF

OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" --query OriginAccessControl.Id --output text)
```

Distribution with two origins: S3 for the app and the ALB for `/api/*` (managed policies:
`CachingOptimized` 658327ea-f89d-4fab-a63d-7e88639e58f6, `CachingDisabled`
4135ea2d-6df8-44a3-9df3-4b5a84be39ad, `AllViewerExceptHostHeader` b689b0a8-53d0-40ab-baf2-68738e2966ac):

```bash
cat > /tmp/cf.json <<JSON
{
  "CallerReference": "$APP-$(date +%s)",
  "Aliases": { "Quantity": 1, "Items": ["$DOMAIN"] },
  "DefaultRootObject": "index.html",
  "Enabled": true,
  "HttpVersion": "http2and3",
  "Comment": "Shiftloom",
  "Origins": { "Quantity": 2, "Items": [
    { "Id": "web", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com", "OriginAccessControlId": "$OAC_ID",
      "S3OriginConfig": { "OriginAccessIdentity": "" } },
    { "Id": "api", "DomainName": "$API_DOMAIN",
      "CustomOriginConfig": { "HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
        "OriginSslProtocols": { "Quantity": 1, "Items": ["TLSv1.2"] } } } ] },
  "DefaultCacheBehavior": { "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6" },
  "CacheBehaviors": { "Quantity": 1, "Items": [
    { "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only",
      "AllowedMethods": { "Quantity": 7, "Items": ["GET","HEAD","OPTIONS","PUT","POST","PATCH","DELETE"],
        "CachedMethods": { "Quantity": 2, "Items": ["GET","HEAD"] } },
      "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
      "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac" } ] },
  "CustomErrorResponses": { "Quantity": 1, "Items": [
    { "ErrorCode": 403, "ResponsePagePath": "/index.html", "ResponseCode": "200", "ErrorCachingMinTTL": 0 } ] },
  "ViewerCertificate": { "ACMCertificateArn": "$CERT_CF", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021" }
}
JSON
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/cf.json --query Distribution.Id --output text)
CF_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query Distribution.DomainName --output text)
```

Let CloudFront (and only this distribution) read the bucket:

```bash
cat > /tmp/bucket-policy.json <<JSON
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow",
  "Principal": { "Service": "cloudfront.amazonaws.com" }, "Action": "s3:GetObject",
  "Resource": "arn:aws:s3:::$BUCKET/*",
  "Condition": { "StringEquals": { "AWS:SourceArn": "arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID" } } }] }
JSON
aws s3api put-bucket-policy --bucket $BUCKET --policy file:///tmp/bucket-policy.json

# Point the domain at CloudFront (Z2FDTNDATAQYW2 is CloudFront's fixed hosted zone)
aws route53 change-resource-record-sets --hosted-zone-id $HOSTED_ZONE_ID --change-batch "{\"Changes\":[{\"Action\":\"UPSERT\",\"ResourceRecordSet\":{\"Name\":\"$DOMAIN\",\"Type\":\"A\",\"AliasTarget\":{\"HostedZoneId\":\"Z2FDTNDATAQYW2\",\"DNSName\":\"$CF_DOMAIN\",\"EvaluateTargetHealth\":false}}}]}"
aws cloudfront wait distribution-deployed --id $DIST_ID
open https://$DOMAIN
```

**Updating the web app:** rebuild, re-run the two `aws s3` commands from step 8, then
`aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html`.

**Amplify Hosting** works too for the web piece alone: connect the repo, set the app root to `web`,
build command `npm ci && npm run build`, output `dist`, and add a rewrite `/api/<*>` →
`https://api.<your domain>/api/<*>` (200 proxy).

---

## 10. Database options

- **Default: SQLite on EFS** (above). Back it up with AWS Backup on the EFS file system:
  `aws backup start-backup-job --backup-vault-name Default --resource-arn arn:aws:elasticfilesystem:$AWS_REGION:$ACCOUNT_ID:file-system/$EFS_ID --iam-role-arn arn:aws:iam::$ACCOUNT_ID:role/service-role/AWSBackupDefaultServiceRole`
- **Scaling past one task: RDS Postgres.** Enable sqlx's `postgres` feature, use `PgPool` in
  `server/src/lib.rs` and port the two-table migration (`TEXT` → `TEXT`/`JSONB`, `AUTOINCREMENT` →
  `GENERATED ALWAYS AS IDENTITY`). Then:

```bash
DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "Shiftloom DB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
aws rds create-db-subnet-group --db-subnet-group-name $APP --db-subnet-group-description Shiftloom --subnet-ids $SUBNET_A $SUBNET_B
aws rds create-db-instance --db-instance-identifier $APP-db --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.micro --allocated-storage 20 --storage-encrypted \
  --master-username shiftloom --manage-master-user-password \
  --db-subnet-group-name $APP --vpc-security-group-ids $DB_SG --no-publicly-accessible --backup-retention-period 7
aws rds wait db-instance-available --db-instance-identifier $APP-db
```

  Store the resulting connection string in Secrets Manager (step 4) and raise `desired-count`.

## 11. Alternative: API on App Runner

Simpler than ECS when you don't need EFS (use RDS for storage, since App Runner has no persistent disk):

```bash
aws iam create-role --role-name $APP-apprunner-ecr --assume-role-policy-document '{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"build.apprunner.amazonaws.com"},"Action":"sts:AssumeRole"}]}'
aws iam attach-role-policy --role-name $APP-apprunner-ecr --policy-arn arn:aws:iam::aws:policy/service-role/AWSAppRunnerServicePolicyForECRAccess
aws apprunner create-service --service-name $APP-api \
  --source-configuration "{\"AuthenticationConfiguration\":{\"AccessRoleArn\":\"arn:aws:iam::$ACCOUNT_ID:role/$APP-apprunner-ecr\"},\"ImageRepository\":{\"ImageIdentifier\":\"$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-api:latest\",\"ImageRepositoryType\":\"ECR\",\"ImageConfiguration\":{\"Port\":\"8080\"}}}" \
  --health-check-configuration Protocol=HTTP,Path=/api/health
```

Point the CloudFront `api` origin at the App Runner URL (it already has HTTPS).

---

## 12. Teardown

```bash
# Web
aws cloudfront get-distribution-config --id $DIST_ID > /tmp/d.json
ETAG=$(jq -r .ETag /tmp/d.json); jq '.DistributionConfig.Enabled=false | .DistributionConfig' /tmp/d.json > /tmp/dc.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dc.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rb s3://$BUCKET --force

# API
aws ecs update-service --cluster $APP --service $APP-api --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-api --force
aws ecs delete-cluster --cluster $APP
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
aws elbv2 wait load-balancers-deleted --load-balancer-arns $ALB_ARN
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws efs delete-access-point --access-point-id $AP_ID
for mt in $(aws efs describe-mount-targets --file-system-id $EFS_ID --query 'MountTargets[].MountTargetId' --output text); do aws efs delete-mount-target --mount-target-id $mt; done
sleep 60 && aws efs delete-file-system --file-system-id $EFS_ID
aws ecr delete-repository --repository-name $APP-api --force
aws logs delete-log-group --log-group-name /ecs/$APP-api
aws iam delete-role-policy --role-name $APP-task --policy-name efs && aws iam delete-role --role-name $APP-task
aws iam delete-role-policy --role-name $APP-exec --policy-name secrets 2>/dev/null
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy && aws iam delete-role --role-name $APP-exec
aws ec2 delete-security-group --group-id $EFS_SG; aws ec2 delete-security-group --group-id $TASK_SG; aws ec2 delete-security-group --group-id $ALB_SG

# Optional pieces
aws rds delete-db-instance --db-instance-identifier $APP-db --skip-final-snapshot 2>/dev/null
aws apprunner list-services --query "ServiceSummaryList[?ServiceName=='$APP-api'].ServiceArn" --output text | xargs -r -n1 aws apprunner delete-service --service-arn
aws secretsmanager delete-secret --secret-id $APP/database-url --force-delete-without-recovery 2>/dev/null
aws acm delete-certificate --certificate-arn $CERT_ALB
aws acm delete-certificate --region us-east-1 --certificate-arn $CERT_CF
# and remove the Route 53 records for $DOMAIN and $API_DOMAIN
```

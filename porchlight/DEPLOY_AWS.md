# Deploying Porchlight on AWS

Porchlight has two deployable pieces plus storage:

| Piece | AWS service |
|---|---|
| Web (static Svelte build) | S3 (private) + CloudFront (Origin Access Control) |
| API (Rust/Axum container) | ECR + ECS Fargate behind an Application Load Balancer |
| Data (SQLite file) | EFS volume mounted into the Fargate task |

CloudFront is the single public entry point. `/*` is served from S3, and `/api/*` and `/ical/*` go to the ALB. This keeps everything on one HTTPS origin, so no CORS setup is needed.

> **Why EFS and not RDS?** The API uses SQLite. That is plenty for a host with dozens of listings, and the whole database stays one file you can back up. Run **one** API task, because SQLite takes a single writer. If you outgrow that, port the queries to Postgres (sqlx supports it) and use RDS. See the appendix.

Everything below uses the AWS CLI v2 and bash. Set these first:

```bash
export AWS_REGION=us-east-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=porchlight
export DOMAIN=stays.example.com          # your hostname (optional but recommended)
```

---

## 0. Prerequisites and IAM

- An IAM user or role that can manage ECR, ECS, EC2 (VPC/SG), ELBv2, EFS, S3, CloudFront, ACM, IAM, Logs and Route 53.
- Docker with buildx, plus Node 22 for the web build.

Create the ECS task **execution** role. It pulls the image and writes logs:

```bash
cat > ecs-trust.json <<'EOF'
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow",
  "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }] }
EOF
aws iam create-role --role-name ${APP}-exec --assume-role-policy-document file://ecs-trust.json
aws iam attach-role-policy --role-name ${APP}-exec \
  --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
```

Create the **task** role. It lets the container mount EFS with IAM auth:

```bash
aws iam create-role --role-name ${APP}-task --assume-role-policy-document file://ecs-trust.json
aws iam put-role-policy --role-name ${APP}-task --policy-name efs --policy-document '{
  "Version":"2012-10-17","Statement":[{"Effect":"Allow",
  "Action":["elasticfilesystem:ClientMount","elasticfilesystem:ClientWrite"],"Resource":"*"}]}'
```

## 1. Networking

Use the default VPC for a small deployment, or your own VPC with two public subnets (for the ALB) and two private subnets with NAT (for tasks).

```bash
export VPC_ID=$(aws ec2 describe-vpcs --filters Name=isDefault,Values=true --query 'Vpcs[0].VpcId' --output text)
export SUBNETS=$(aws ec2 describe-subnets --filters Name=vpc-id,Values=$VPC_ID --query 'Subnets[0:2].SubnetId' --output text | tr '\t' ',')

# Security groups: ALB (80/443 from the world) -> API (8080 from ALB) -> EFS (2049 from API)
export ALB_SG=$(aws ec2 create-security-group --group-name ${APP}-alb --description "alb" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG --protocol tcp --port 443 --cidr 0.0.0.0/0
aws ec2 authorize-security-group-ingress --group-id $ALB_SG --protocol tcp --port 80  --cidr 0.0.0.0/0

export API_SG=$(aws ec2 create-security-group --group-name ${APP}-api --description "api" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $API_SG --protocol tcp --port 8080 --source-group $ALB_SG

export EFS_SG=$(aws ec2 create-security-group --group-name ${APP}-efs --description "efs" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $EFS_SG --protocol tcp --port 2049 --source-group $API_SG
```

## 2. Storage: EFS for the SQLite file

```bash
export EFS_ID=$(aws efs create-file-system --encrypted --performance-mode generalPurpose \
  --tags Key=Name,Value=${APP}-data --query FileSystemId --output text)
sleep 15
for s in ${SUBNETS//,/ }; do
  aws efs create-mount-target --file-system-id $EFS_ID --subnet-id $s --security-groups $EFS_SG
done
# Access point owned by the container's non-root uid (10001)
export AP_ID=$(aws efs create-access-point --file-system-id $EFS_ID \
  --posix-user Uid=10001,Gid=10001 \
  --root-directory 'Path=/porchlight,CreationInfo={OwnerUid=10001,OwnerGid=10001,Permissions=750}' \
  --query AccessPointId --output text)
```

Turn on backups: `aws efs put-backup-policy --file-system-id $EFS_ID --backup-policy Status=ENABLED`.

## 3. API: ECR → ECS Fargate → ALB

### 3a. Build and push the image

```bash
aws ecr create-repository --repository-name ${APP}-api
aws ecr get-login-password | docker login --username AWS --password-stdin ${ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com
docker buildx build --platform linux/amd64 -t ${ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/${APP}-api:v1 ./backend --push
```

### 3b. Load balancer and target group

```bash
export ALB_ARN=$(aws elbv2 create-load-balancer --name ${APP}-alb --type application \
  --subnets ${SUBNETS//,/ } --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
export ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)
export TG_ARN=$(aws elbv2 create-target-group --name ${APP}-api --protocol HTTP --port 8080 \
  --vpc-id $VPC_ID --target-type ip --health-check-path /api/health \
  --query 'TargetGroups[0].TargetGroupArn' --output text)
```

**HTTPS between CloudFront and the ALB.** Request an ACM certificate in your region for an origin hostname such as `api-origin.$DOMAIN`, validate it with DNS, and point a Route 53 alias at the ALB:

```bash
export ALB_CERT=$(aws acm request-certificate --domain-name api-origin.$DOMAIN --validation-method DNS --query CertificateArn --output text)
# add the CNAME shown by: aws acm describe-certificate --certificate-arn $ALB_CERT ; then wait:
aws acm wait certificate-validated --certificate-arn $ALB_CERT
aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --certificates CertificateArn=$ALB_CERT --default-actions Type=forward,TargetGroupArn=$TG_ARN
```

If you have no domain yet, create an HTTP:80 listener instead and use `origin-protocol-policy http-only` in step 4. That is fine for a demo, but not recommended for production.

### 3c. Logs, cluster and task definition

```bash
aws logs create-log-group --log-group-name /ecs/${APP}-api
aws ecs create-cluster --cluster-name ${APP}

cat > taskdef.json <<EOF
{
  "family": "${APP}-api",
  "requiresCompatibilities": ["FARGATE"],
  "networkMode": "awsvpc",
  "cpu": "256", "memory": "512",
  "executionRoleArn": "arn:aws:iam::${ACCOUNT_ID}:role/${APP}-exec",
  "taskRoleArn": "arn:aws:iam::${ACCOUNT_ID}:role/${APP}-task",
  "runtimePlatform": { "cpuArchitecture": "X86_64", "operatingSystemFamily": "LINUX" },
  "containerDefinitions": [{
    "name": "api",
    "image": "${ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/${APP}-api:v1",
    "portMappings": [{ "containerPort": 8080 }],
    "environment": [
      { "name": "DATABASE_URL", "value": "sqlite:///data/porchlight.db" },
      { "name": "SEED_DEMO",    "value": "false" },
      { "name": "RUST_LOG",     "value": "info" }
    ],
    "mountPoints": [{ "sourceVolume": "data", "containerPath": "/data" }],
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/${APP}-api", "awslogs-region": "${AWS_REGION}", "awslogs-stream-prefix": "api" } },
    "healthCheck": { "command": ["CMD-SHELL", "curl -fsS http://localhost:8080/api/health || exit 1"], "interval": 15, "retries": 3 }
  }],
  "volumes": [{ "name": "data", "efsVolumeConfiguration": {
    "fileSystemId": "${EFS_ID}", "transitEncryption": "ENABLED",
    "authorizationConfig": { "accessPointId": "${AP_ID}", "iam": "ENABLED" } } }]
}
EOF
aws ecs register-task-definition --cli-input-json file://taskdef.json
```

**Secrets.** Porchlight has no secrets today. When you add some (for example an SMTP password for message delivery), store them in Secrets Manager and reference them from the container definition:

```bash
aws secretsmanager create-secret --name ${APP}/smtp-password --secret-string 'change-me'
# in containerDefinitions[0]:  "secrets": [{ "name": "SMTP_PASSWORD", "valueFrom": "<secret ARN>" }]
# and grant the exec role secretsmanager:GetSecretValue on that ARN
```

### 3d. Service (exactly one task, because SQLite takes a single writer)

```bash
aws ecs create-service --cluster ${APP} --service-name api --task-definition ${APP}-api \
  --desired-count 1 --launch-type FARGATE \
  --deployment-configuration maximumPercent=100,minimumHealthyPercent=0 \
  --network-configuration "awsvpcConfiguration={subnets=[${SUBNETS}],securityGroups=[${API_SG}],assignPublicIp=ENABLED}" \
  --load-balancers targetGroupArn=${TG_ARN},containerName=api,containerPort=8080
aws ecs wait services-stable --cluster ${APP} --services api
```

`maximumPercent=100` stops a deploy from running two writers at once. Expect a few seconds of downtime on each deploy. In private subnets with NAT, use `assignPublicIp=DISABLED`.

## 4. Web: S3 + CloudFront

```bash
export BUCKET=${APP}-web-${ACCOUNT_ID}
aws s3api create-bucket --bucket $BUCKET   # outside us-east-1 add: --create-bucket-configuration LocationConstraint=$AWS_REGION
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true

(cd frontend && npm ci && npm run build)
aws s3 sync frontend/dist s3://$BUCKET --delete --cache-control "public,max-age=31536000,immutable" --exclude index.html
aws s3 cp frontend/dist/index.html s3://$BUCKET/index.html --cache-control "no-cache"
```

The CloudFront viewer certificate **must be in us-east-1**:

```bash
export CF_CERT=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm wait certificate-validated --region us-east-1 --certificate-arn $CF_CERT   # after adding the DNS CNAME

export OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=${APP}-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query 'OriginAccessControl.Id' --output text)
```

Create the distribution with two origins. The managed policy IDs are CachingOptimized (`658327ea-…`), CachingDisabled (`4135ea2d-…`) and AllViewerExceptHostHeader (`b689b0a8-…`):

```bash
cat > cf.json <<EOF
{
  "CallerReference": "${APP}-$(date +%s)",
  "Aliases": { "Quantity": 1, "Items": ["${DOMAIN}"] },
  "DefaultRootObject": "index.html",
  "Enabled": true,
  "Origins": { "Quantity": 2, "Items": [
    { "Id": "web", "DomainName": "${BUCKET}.s3.${AWS_REGION}.amazonaws.com",
      "OriginAccessControlId": "${OAC_ID}", "S3OriginConfig": { "OriginAccessIdentity": "" } },
    { "Id": "api", "DomainName": "api-origin.${DOMAIN}",
      "CustomOriginConfig": { "HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only" } }
  ]},
  "DefaultCacheBehavior": { "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https",
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6", "Compress": true },
  "CacheBehaviors": { "Quantity": 2, "Items": [
    { "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only",
      "AllowedMethods": { "Quantity": 7, "Items": ["GET","HEAD","OPTIONS","PUT","POST","PATCH","DELETE"],
        "CachedMethods": { "Quantity": 2, "Items": ["GET","HEAD"] } },
      "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
      "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac" },
    { "PathPattern": "/ical/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "redirect-to-https",
      "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
      "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac" }
  ]},
  "CustomErrorResponses": { "Quantity": 1, "Items": [
    { "ErrorCode": 403, "ResponsePagePath": "/index.html", "ResponseCode": "200", "ErrorCachingMinTTL": 0 } ]},
  "ViewerCertificate": { "ACMCertificateArn": "${CF_CERT}", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021" },
  "Comment": "Porchlight"
}
EOF
export DIST_ID=$(aws cloudfront create-distribution --distribution-config file://cf.json --query 'Distribution.Id' --output text)

# Let only this distribution read the bucket
aws s3api put-bucket-policy --bucket $BUCKET --policy "{
  \"Version\":\"2012-10-17\",\"Statement\":[{\"Effect\":\"Allow\",
  \"Principal\":{\"Service\":\"cloudfront.amazonaws.com\"},\"Action\":\"s3:GetObject\",
  \"Resource\":\"arn:aws:s3:::${BUCKET}/*\",
  \"Condition\":{\"StringEquals\":{\"AWS:SourceArn\":\"arn:aws:cloudfront::${ACCOUNT_ID}:distribution/${DIST_ID}\"}}}]}"
```

Finally, create a Route 53 alias record from `$DOMAIN` to the distribution's `*.cloudfront.net` domain. Open `https://$DOMAIN`. In the **Sync** tab, the export URLs then point at `https://$DOMAIN/ical/<token>.ics`, ready to paste into each channel.

**Alternative:** Amplify Hosting can host `frontend/dist` with a rewrite of `/api/<*>` and `/ical/<*>` to the ALB hostname. CloudFront is used above because it gives you full control over the cache behaviours.

## 5. Updating

```bash
# API
docker buildx build --platform linux/amd64 -t ${ACCOUNT_ID}.dkr.ecr.${AWS_REGION}.amazonaws.com/${APP}-api:v2 ./backend --push
sed -i 's/:v1"/:v2"/' taskdef.json && aws ecs register-task-definition --cli-input-json file://taskdef.json
aws ecs update-service --cluster ${APP} --service api --task-definition ${APP}-api

# Web
(cd frontend && npm run build) && aws s3 sync frontend/dist s3://$BUCKET --delete
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

## 6. Teardown

```bash
aws ecs update-service --cluster ${APP} --service api --desired-count 0
aws ecs delete-service --cluster ${APP} --service api --force
aws ecs delete-cluster --cluster ${APP}
for l in $(aws elbv2 describe-listeners --load-balancer-arn $ALB_ARN --query 'Listeners[].ListenerArn' --output text); do aws elbv2 delete-listener --listener-arn $l; done
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN && sleep 30
aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws ecr delete-repository --repository-name ${APP}-api --force
aws logs delete-log-group --log-group-name /ecs/${APP}-api

# CloudFront must be disabled before deletion
ETAG=$(aws cloudfront get-distribution-config --id $DIST_ID --query ETag --output text)
aws cloudfront get-distribution-config --id $DIST_ID --query DistributionConfig > dc.json
sed -i 's/"Enabled": true/"Enabled": false/' dc.json
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file://dc.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rb s3://$BUCKET --force

# EFS (⚠ deletes your data — take a backup first)
for m in $(aws efs describe-mount-targets --file-system-id $EFS_ID --query 'MountTargets[].MountTargetId' --output text); do aws efs delete-mount-target --mount-target-id $m; done
sleep 30 && aws efs delete-access-point --access-point-id $AP_ID && aws efs delete-file-system --file-system-id $EFS_ID

aws ec2 delete-security-group --group-id $EFS_SG; aws ec2 delete-security-group --group-id $API_SG; aws ec2 delete-security-group --group-id $ALB_SG
aws acm delete-certificate --certificate-arn $ALB_CERT
aws acm delete-certificate --region us-east-1 --certificate-arn $CF_CERT
aws iam delete-role-policy --role-name ${APP}-task --policy-name efs && aws iam delete-role --role-name ${APP}-task
aws iam detach-role-policy --role-name ${APP}-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy && aws iam delete-role --role-name ${APP}-exec
```

---

## Appendix: moving to RDS Postgres

If you need several API replicas, swap the `sqlite` feature for `postgres` in `backend/Cargo.toml`, change `SqlitePool` to `PgPool`, and change the `?` placeholders to `$1…`. Then:

```bash
aws rds create-db-instance --db-instance-identifier ${APP}-db --engine postgres --db-instance-class db.t4g.micro \
  --allocated-storage 20 --master-username porchlight --manage-master-user-password \
  --vpc-security-group-ids <db-sg allowing 5432 from $API_SG> --no-publicly-accessible
```

Pass the connection string through Secrets Manager as `DATABASE_URL`, remove the EFS volume, and raise `desired-count`.

**Rough cost** (us-east-1, light traffic): Fargate 0.25 vCPU ≈ $9/mo, ALB ≈ $16/mo, EFS and S3 are pennies, and CloudFront is on the free tier.

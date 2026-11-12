# Deploying Sluice on AWS

Sluice ships as three independently deployable pieces:

| Piece | AWS service | Why |
| --- | --- | --- |
| Web UI (static SPA) | **S3 + CloudFront** | No servers, global CDN, pennies per month |
| API + engine (Rust container) | **ECS Fargate** behind an **Application Load Balancer** | Stateless container, auto-restarts, rolling deploys |
| Database | **RDS for PostgreSQL** | Managed backups, Multi-AZ optional |

CloudFront serves the UI and forwards `/api/*` to the ALB, so the browser sees a single origin and no CORS setup is needed.

```
browser ──HTTPS──► CloudFront ──/*──────► S3 bucket (web/dist)
                        └──────/api/*──► ALB (HTTPS) ──► ECS Fargate tasks ──► RDS Postgres
```

Everything below uses the AWS CLI v2. Set these once per shell:

```bash
export AWS_REGION=us-east-1
export ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export APP=sluice
export DOMAIN=sluice.example.com        # the UI hostname
export API_DOMAIN=api.sluice.example.com # the ALB hostname (CloudFront origin)
```

> Prerequisites: AWS CLI v2 configured with an admin-ish profile, Docker, Node 22, a Route 53 hosted zone for your domain (or any DNS you can add CNAMEs to).

---

## 0. Networking (VPC)

Use the default VPC to keep things simple, or your own VPC with two public subnets (for the ALB) and two private subnets (for Fargate and RDS) in different AZs.

```bash
export VPC_ID=$(aws ec2 describe-vpcs --filters Name=isDefault,Values=true --query 'Vpcs[0].VpcId' --output text)
export SUBNETS=$(aws ec2 describe-subnets --filters Name=vpc-id,Values=$VPC_ID --query 'Subnets[0:2].SubnetId' --output text | tr '\t' ',')
echo $VPC_ID $SUBNETS
```

Security groups follow a least-privilege chain (ALB → tasks → DB):

```bash
ALB_SG=$(aws ec2 create-security-group --group-name $APP-alb --description "Sluice ALB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $ALB_SG --protocol tcp --port 443 --cidr 0.0.0.0/0

TASK_SG=$(aws ec2 create-security-group --group-name $APP-task --description "Sluice tasks" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $TASK_SG --protocol tcp --port 8080 --source-group $ALB_SG

DB_SG=$(aws ec2 create-security-group --group-name $APP-db --description "Sluice DB" --vpc-id $VPC_ID --query GroupId --output text)
aws ec2 authorize-security-group-ingress --group-id $DB_SG --protocol tcp --port 5432 --source-group $TASK_SG
```

---

## 1. Database — RDS PostgreSQL

```bash
aws rds create-db-subnet-group --db-subnet-group-name $APP \
  --db-subnet-group-description "Sluice" --subnet-ids ${SUBNETS//,/ }

aws rds create-db-instance \
  --db-instance-identifier $APP-db \
  --engine postgres --engine-version 16 \
  --db-instance-class db.t4g.micro --allocated-storage 20 --storage-type gp3 \
  --db-name sluice --master-username sluice \
  --manage-master-user-password \
  --vpc-security-group-ids $DB_SG --db-subnet-group-name $APP \
  --no-publicly-accessible --backup-retention-period 7 --storage-encrypted

aws rds wait db-instance-available --db-instance-identifier $APP-db
DB_HOST=$(aws rds describe-db-instances --db-instance-identifier $APP-db --query 'DBInstances[0].Endpoint.Address' --output text)
DB_SECRET_ARN=$(aws rds describe-db-instances --db-instance-identifier $APP-db --query 'DBInstances[0].MasterUserSecret.SecretArn' --output text)
```

`--manage-master-user-password` stores the password in **Secrets Manager**. The server reads a single `DATABASE_URL`, so build that URL into its own secret:

```bash
DB_PASS=$(aws secretsmanager get-secret-value --secret-id $DB_SECRET_ARN --query SecretString --output text | python3 -c 'import json,sys,urllib.parse;print(urllib.parse.quote(json.load(sys.stdin)["password"],safe=""))')
URL_SECRET_ARN=$(aws secretsmanager create-secret --name $APP/database-url \
  --secret-string "postgres://sluice:${DB_PASS}@${DB_HOST}:5432/sluice?sslmode=require" \
  --query ARN --output text)
unset DB_PASS
```

The server creates its tables on startup, so you don't need to run a separate migration step.

> RDS rotates the managed master password. If you enable rotation, either update `sluice/database-url` from a rotation Lambda or create a dedicated `sluice_app` DB user with a static secret.

---

## 2. API — container image in ECR

```bash
aws ecr create-repository --repository-name $APP-server --image-scanning-configuration scanOnPush=true
aws ecr get-login-password | docker login --username AWS --password-stdin $ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com

export IMAGE=$ACCOUNT_ID.dkr.ecr.$AWS_REGION.amazonaws.com/$APP-server:$(git rev-parse --short HEAD 2>/dev/null || date +%s)
docker build --platform linux/arm64 -t $IMAGE ./server
docker push $IMAGE
```

(The commands use ARM64/Graviton because it's cheaper. For x86, use `--platform linux/amd64` and `X86_64` below.)

## 3. API — IAM roles

```bash
cat > /tmp/ecs-trust.json <<'EOF'
{ "Version": "2012-10-17", "Statement": [{ "Effect": "Allow",
  "Principal": { "Service": "ecs-tasks.amazonaws.com" }, "Action": "sts:AssumeRole" }] }
EOF

# Execution role: pull image, write logs, read the one secret
aws iam create-role --role-name $APP-exec --assume-role-policy-document file:///tmp/ecs-trust.json
aws iam attach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam put-role-policy --role-name $APP-exec --policy-name read-db-secret --policy-document "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [{ \"Effect\": \"Allow\", \"Action\": \"secretsmanager:GetSecretValue\", \"Resource\": \"$URL_SECRET_ARN\" }] }"

# Task role: the app itself needs no AWS permissions
aws iam create-role --role-name $APP-task --assume-role-policy-document file:///tmp/ecs-trust.json
```

## 4. API — ECS cluster, task definition, ALB, service

```bash
aws ecs create-cluster --cluster-name $APP
aws logs create-log-group --log-group-name /ecs/$APP-server
aws logs put-retention-policy --log-group-name /ecs/$APP-server --retention-in-days 30

cat > /tmp/taskdef.json <<EOF
{
  "family": "$APP-server",
  "networkMode": "awsvpc",
  "requiresCompatibilities": ["FARGATE"],
  "cpu": "256", "memory": "512",
  "runtimePlatform": { "cpuArchitecture": "ARM64", "operatingSystemFamily": "LINUX" },
  "executionRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-exec",
  "taskRoleArn": "arn:aws:iam::$ACCOUNT_ID:role/$APP-task",
  "containerDefinitions": [{
    "name": "server",
    "image": "$IMAGE",
    "essential": true,
    "portMappings": [{ "containerPort": 8080, "protocol": "tcp" }],
    "environment": [
      { "name": "PORT", "value": "8080" },
      { "name": "RUST_LOG", "value": "sluice_server=info,tower_http=info" }
    ],
    "secrets": [{ "name": "DATABASE_URL", "valueFrom": "$URL_SECRET_ARN" }],
    "healthCheck": { "command": ["CMD", "sluice-server", "healthcheck"], "interval": 15, "timeout": 3, "retries": 3, "startPeriod": 10 },
    "logConfiguration": { "logDriver": "awslogs", "options": {
      "awslogs-group": "/ecs/$APP-server", "awslogs-region": "$AWS_REGION", "awslogs-stream-prefix": "server" } }
  }]
}
EOF
aws ecs register-task-definition --cli-input-json file:///tmp/taskdef.json
```

**HTTPS certificate for the ALB** (ACM, in the same region as the ALB):

```bash
API_CERT_ARN=$(aws acm request-certificate --domain-name $API_DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --certificate-arn $API_CERT_ARN --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
# → add that CNAME to your DNS, then:
aws acm wait certificate-validated --certificate-arn $API_CERT_ARN
```

**Load balancer + target group:**

```bash
ALB_ARN=$(aws elbv2 create-load-balancer --name $APP-alb --type application --scheme internet-facing \
  --subnets ${SUBNETS//,/ } --security-groups $ALB_SG --query 'LoadBalancers[0].LoadBalancerArn' --output text)
ALB_DNS=$(aws elbv2 describe-load-balancers --load-balancer-arns $ALB_ARN --query 'LoadBalancers[0].DNSName' --output text)

TG_ARN=$(aws elbv2 create-target-group --name $APP-tg --protocol HTTP --port 8080 --vpc-id $VPC_ID \
  --target-type ip --health-check-path /api/health --health-check-interval-seconds 15 \
  --query 'TargetGroups[0].TargetGroupArn' --output text)

aws elbv2 create-listener --load-balancer-arn $ALB_ARN --protocol HTTPS --port 443 \
  --certificates CertificateArn=$API_CERT_ARN --ssl-policy ELBSecurityPolicy-TLS13-1-2-2021-06 \
  --default-actions Type=forward,TargetGroupArn=$TG_ARN
```

Point `$API_DOMAIN` at the ALB (CNAME → `$ALB_DNS`, or a Route 53 alias record).

**Service:**

```bash
aws ecs create-service --cluster $APP --service-name $APP-server \
  --task-definition $APP-server --desired-count 2 --launch-type FARGATE \
  --network-configuration "awsvpcConfiguration={subnets=[$SUBNETS],securityGroups=[$TASK_SG],assignPublicIp=ENABLED}" \
  --load-balancers targetGroupArn=$TG_ARN,containerName=server,containerPort=8080 \
  --health-check-grace-period-seconds 30 \
  --deployment-configuration "deploymentCircuitBreaker={enable=true,rollback=true}"

aws ecs wait services-stable --cluster $APP --services $APP-server
curl https://$API_DOMAIN/api/health
```

> In private subnets, set `assignPublicIp=DISABLED` and give the subnets a NAT gateway or VPC endpoints for ECR, CloudWatch Logs and Secrets Manager.

**Deploying a new API version:** build and push a new `$IMAGE`, re-run `register-task-definition`, then run:

```bash
aws ecs update-service --cluster $APP --service $APP-server --task-definition $APP-server --force-new-deployment
```

**Alternative — App Runner:** if you don't want an ALB, App Runner can run the same ECR image (`port 8080`, health check path `/api/health`, `DATABASE_URL` from Secrets Manager). Attach a VPC connector so it can reach RDS.

---

## 5. Web UI — S3 + CloudFront

**Build:**

```bash
cd web && npm ci && npm run build && cd ..
```

**Bucket** (private; only CloudFront can read it):

```bash
export BUCKET=$APP-web-$ACCOUNT_ID
aws s3api create-bucket --bucket $BUCKET --region $AWS_REGION $( [ "$AWS_REGION" != us-east-1 ] && echo --create-bucket-configuration LocationConstraint=$AWS_REGION )
aws s3api put-public-access-block --bucket $BUCKET --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
```

**Upload.** Hashed assets get cached for a year, and `index.html` is never cached:

```bash
aws s3 sync web/dist s3://$BUCKET --delete --exclude index.html --cache-control "public,max-age=31536000,immutable"
aws s3 cp web/dist/index.html s3://$BUCKET/index.html --cache-control "no-cache"
```

**Certificate for CloudFront.** It must be issued in **us-east-1**:

```bash
WEB_CERT_ARN=$(aws acm request-certificate --region us-east-1 --domain-name $DOMAIN --validation-method DNS --query CertificateArn --output text)
aws acm describe-certificate --region us-east-1 --certificate-arn $WEB_CERT_ARN --query 'Certificate.DomainValidationOptions[0].ResourceRecord'
aws acm wait certificate-validated --region us-east-1 --certificate-arn $WEB_CERT_ARN
```

**Origin Access Control + distribution.** There are two origins: S3 for the app and the ALB for `/api/*`. The behaviours use AWS managed policies: `CachingOptimized` for S3, and `CachingDisabled` with `AllViewerExceptHostHeader` for the API.

```bash
OAC_ID=$(aws cloudfront create-origin-access-control --origin-access-control-config \
  "Name=$APP-oac,SigningProtocol=sigv4,SigningBehavior=always,OriginAccessControlOriginType=s3" \
  --query 'OriginAccessControl.Id' --output text)

cat > /tmp/cf.json <<EOF
{
  "CallerReference": "$APP-$(date +%s)",
  "Comment": "Sluice",
  "Enabled": true,
  "Aliases": { "Quantity": 1, "Items": ["$DOMAIN"] },
  "DefaultRootObject": "index.html",
  "HttpVersion": "http2and3",
  "PriceClass": "PriceClass_100",
  "ViewerCertificate": { "ACMCertificateArn": "$WEB_CERT_ARN", "SSLSupportMethod": "sni-only", "MinimumProtocolVersion": "TLSv1.2_2021" },
  "Origins": { "Quantity": 2, "Items": [
    { "Id": "web", "DomainName": "$BUCKET.s3.$AWS_REGION.amazonaws.com",
      "OriginAccessControlId": "$OAC_ID", "S3OriginConfig": { "OriginAccessIdentity": "" } },
    { "Id": "api", "DomainName": "$API_DOMAIN",
      "CustomOriginConfig": { "HTTPPort": 80, "HTTPSPort": 443, "OriginProtocolPolicy": "https-only",
        "OriginSslProtocols": { "Quantity": 1, "Items": ["TLSv1.2"] } } }
  ]},
  "DefaultCacheBehavior": {
    "TargetOriginId": "web", "ViewerProtocolPolicy": "redirect-to-https", "Compress": true,
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6"
  },
  "CacheBehaviors": { "Quantity": 1, "Items": [{
    "PathPattern": "/api/*", "TargetOriginId": "api", "ViewerProtocolPolicy": "https-only",
    "AllowedMethods": { "Quantity": 7, "Items": ["GET","HEAD","OPTIONS","PUT","POST","PATCH","DELETE"],
      "CachedMethods": { "Quantity": 2, "Items": ["GET","HEAD"] } },
    "CachePolicyId": "4135ea2d-6df8-44a3-9df3-4b5a84be39ad",
    "OriginRequestPolicyId": "b689b0a8-53d0-40ab-baf2-68738e2966ac"
  }]},
  "CustomErrorResponses": { "Quantity": 1, "Items": [
    { "ErrorCode": 403, "ResponsePagePath": "/index.html", "ResponseCode": "200", "ErrorCachingMinTTL": 0 } ] }
}
EOF
DIST_ID=$(aws cloudfront create-distribution --distribution-config file:///tmp/cf.json --query 'Distribution.Id' --output text)
DIST_DOMAIN=$(aws cloudfront get-distribution --id $DIST_ID --query 'Distribution.DomainName' --output text)
```

Allow only that distribution to read the bucket:

```bash
aws s3api put-bucket-policy --bucket $BUCKET --policy "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [{ \"Effect\": \"Allow\", \"Principal\": { \"Service\": \"cloudfront.amazonaws.com\" },
    \"Action\": \"s3:GetObject\", \"Resource\": \"arn:aws:s3:::$BUCKET/*\",
    \"Condition\": { \"StringEquals\": { \"AWS:SourceArn\": \"arn:aws:cloudfront::$ACCOUNT_ID:distribution/$DIST_ID\" } } }] }"
```

Point `$DOMAIN` at `$DIST_DOMAIN` (a Route 53 alias, or a CNAME). Once the distribution is deployed (`aws cloudfront wait distribution-deployed --id $DIST_ID`), open `https://$DOMAIN`. The badge should read **Server engine**.

**Redeploying the UI:** run the two upload commands again, then:

```bash
aws cloudfront create-invalidation --distribution-id $DIST_ID --paths /index.html
```

**Alternative — Amplify Hosting:** connect the repo, set the app root to `web`, use the build command `npm ci && npm run build` with output dir `dist`, and add a rewrite from `/api/<*>` to `https://$API_DOMAIN/api/<*>` (200 proxy).

> Hosting the UI and API on different origins (for example, no CloudFront `/api` behaviour)? Set `CORS_ORIGINS=https://$DOMAIN` in the task definition's `environment`.

---

## 6. Production checklist

- Turn on RDS Multi-AZ and deletion protection (`aws rds modify-db-instance --multi-az --deletion-protection`).
- Add ECS service auto scaling on CPU (`aws application-autoscaling register-scalable-target ...`).
- Attach AWS WAF to CloudFront with the managed common rule set.
- Put Sluice behind your SSO (for example, ALB OIDC authentication or CloudFront + Cognito) until built-in auth lands.
- Set CloudWatch alarms on ALB 5xx, target health and RDS free storage.

---

## 7. Teardown

Run these in reverse order of creation:

```bash
# Web
aws cloudfront get-distribution-config --id $DIST_ID > /tmp/dc.json
ETAG=$(python3 -c 'import json;print(json.load(open("/tmp/dc.json"))["ETag"])')
python3 -c 'import json;d=json.load(open("/tmp/dc.json"))["DistributionConfig"];d["Enabled"]=False;json.dump(d,open("/tmp/dc2.json","w"))'
aws cloudfront update-distribution --id $DIST_ID --if-match $ETAG --distribution-config file:///tmp/dc2.json
aws cloudfront wait distribution-deployed --id $DIST_ID
aws cloudfront delete-distribution --id $DIST_ID --if-match $(aws cloudfront get-distribution --id $DIST_ID --query ETag --output text)
aws cloudfront delete-origin-access-control --id $OAC_ID --if-match $(aws cloudfront get-origin-access-control --id $OAC_ID --query ETag --output text)
aws s3 rm s3://$BUCKET --recursive && aws s3api delete-bucket --bucket $BUCKET
aws acm delete-certificate --region us-east-1 --certificate-arn $WEB_CERT_ARN

# API
aws ecs update-service --cluster $APP --service $APP-server --desired-count 0
aws ecs delete-service --cluster $APP --service $APP-server --force
aws elbv2 delete-load-balancer --load-balancer-arn $ALB_ARN
sleep 30 && aws elbv2 delete-target-group --target-group-arn $TG_ARN
aws ecs delete-cluster --cluster $APP
aws ecr delete-repository --repository-name $APP-server --force
aws logs delete-log-group --log-group-name /ecs/$APP-server
aws acm delete-certificate --certificate-arn $API_CERT_ARN
aws iam delete-role-policy --role-name $APP-exec --policy-name read-db-secret
aws iam detach-role-policy --role-name $APP-exec --policy-arn arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy
aws iam delete-role --role-name $APP-exec && aws iam delete-role --role-name $APP-task

# Database (drop --skip-final-snapshot to keep a snapshot)
aws rds delete-db-instance --db-instance-identifier $APP-db --skip-final-snapshot --delete-automated-backups
aws rds wait db-instance-deleted --db-instance-identifier $APP-db
aws rds delete-db-subnet-group --db-subnet-group-name $APP
aws secretsmanager delete-secret --secret-id $URL_SECRET_ARN --force-delete-without-recovery

# Network
aws ec2 delete-security-group --group-id $DB_SG
aws ec2 delete-security-group --group-id $TASK_SG
aws ec2 delete-security-group --group-id $ALB_SG
```

# Gigabytes - Cloud Storage Desktop Client

A desktop application for Linux and Windows that mounts a 10TB virtual drive backed by AWS EFS.

## Architecture

- **Backend**: Node.js/TypeScript with Express, PostgreSQL, Prisma ORM
- **Desktop Client**: Rust with FUSE (Linux) and WinFSP (Windows)
- **Web Dashboard**: React + Vite + TailwindCSS
- **Payments**: Stripe
- **Cloud Storage**: AWS EFS with per-user Access Points
- **Authentication**: JWT with refresh tokens

## Project Structure

```
gigabytes/
├── backend/          # Node.js/TypeScript API
├── client/           # Rust desktop client
├── web/              # React web dashboard
├── infra/            # Terraform infrastructure
└── docker-compose.yml
```

## Getting Started

### Prerequisites

- Node.js 18+
- PostgreSQL 16+
- Rust 1.70+
- Docker & Docker Compose (optional)
- AWS Account (for production)
- Stripe Account

### Development Setup

1. **Clone and install dependencies**

```bash
# Backend
cd backend
npm install
cp ../.env.example .env
# Edit .env with your configuration

# Web
cd ../web
npm install

# Client
cd ../client
cargo build
```

2. **Start with Docker Compose**

```bash
# Start PostgreSQL and services
docker-compose up -d postgres

# Or start everything
docker-compose up -d
```

3. **Run database migrations**

```bash
cd backend
npm run db:push
npm run db:generate
```

4. **Start development servers**

```bash
# Terminal 1 - Backend
cd backend
npm run dev

# Terminal 2 - Web
cd web
npm run dev

# Terminal 3 - Client (optional)
cd client
cargo run
```

5. **Access the application**

- Web Dashboard: http://localhost:5173
- API: http://localhost:3000
- API Health: http://localhost:3000/health

### Stripe Setup

1. Create a Stripe account at https://stripe.com
2. Create a product with a monthly price ($9.99/month)
3. Copy the API keys and Price ID to `.env`
4. For local testing, use Stripe CLI:

```bash
stripe listen --forward-to localhost:3000/api/webhooks/stripe
```

### AWS Setup (Production)

1. Configure AWS credentials
2. Run Terraform to provision infrastructure:

```bash
cd infra/terraform
terraform init
terraform plan
terraform apply
```

3. Update `.env` with EFS configuration from Terraform outputs

## API Endpoints

### Authentication
- `POST /api/auth/register` - Register new user
- `POST /api/auth/login` - Login
- `POST /api/auth/refresh` - Refresh access token
- `POST /api/auth/logout` - Logout
- `POST /api/auth/forgot-password` - Request password reset
- `POST /api/auth/reset-password` - Reset password
- `GET /api/auth/verify-email/:token` - Verify email

### Users
- `GET /api/users/me` - Get current user
- `PATCH /api/users/me` - Update profile
- `PATCH /api/users/me/password` - Change password
- `DELETE /api/users/me` - Delete account

### Subscriptions
- `POST /api/subscriptions/create-checkout` - Create Stripe checkout
- `GET /api/subscriptions/status` - Get subscription status
- `POST /api/subscriptions/cancel` - Cancel subscription
- `POST /api/subscriptions/reactivate` - Reactivate subscription
- `GET /api/subscriptions/portal` - Get billing portal URL

### Storage
- `GET /api/storage/credentials` - Get EFS mount credentials
- `GET /api/storage/usage` - Get storage usage
- `GET /api/storage/status` - Get storage status

## Desktop Client Usage

```bash
# Login
gigabytes login

# Check status
gigabytes status

# Mount drive
gigabytes mount

# Unmount
gigabytes unmount

# Show usage
gigabytes usage

# Run with system tray
gigabytes
```

## Building for Production

### Backend

```bash
cd backend
npm run build
npm start
```

### Web Dashboard

```bash
cd web
npm run build
# Serve dist/ with nginx or any static server
```

### Desktop Client

```bash
cd client
cargo build --release
# Binary at target/release/gigabytes
```

## Security Features

- Passwords hashed with Argon2id
- JWT access tokens (15min expiry)
- Refresh tokens (7 days, stored hashed)
- Rate limiting on all endpoints
- CORS and security headers (Helmet.js)
- Input validation with Zod
- Encrypted EFS storage at rest
- TLS encryption in transit

## License

Proprietary - All rights reserved

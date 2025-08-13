# Matrix Mind Trading Agent - Database Setup

## Prerequisites
- PostgreSQL 15+ installed
- Environment variables configured

## 1. Install PostgreSQL (if not already installed)

### macOS (using Homebrew)
```bash
brew install postgresql@15
brew services start postgresql@15
```

### Docker (Alternative)
```bash
docker run --name matrix_mind_db \
  -e POSTGRES_PASSWORD=your_password \
  -e POSTGRES_DB=matrix_mind_trading \
  -p 5432:5432 \
  -d postgres:15
```

## 2. Create Database and User

```sql
-- Connect as postgres user
psql postgres

-- Create database
CREATE DATABASE matrix_mind_trading;

-- Create user (optional, for production)
CREATE USER matrix_mind_user WITH PASSWORD 'your_secure_password';
GRANT ALL PRIVILEGES ON DATABASE matrix_mind_trading TO matrix_mind_user;

-- Exit
\q
```

## 3. Configure Environment Variables

Create or update `.env` file in the data directory:

```env
# Database Configuration
DATABASE_URL=postgresql://postgres:your_password@localhost:5432/matrix_mind_trading

# Or with custom user:
# DATABASE_URL=postgresql://matrix_mind_user:your_secure_password@localhost:5432/matrix_mind_trading

# Kite Connect API
KITE_API_KEY=your_api_key
KITE_API_SECRET=your_api_secret
KITE_ACCESS_TOKEN=your_access_token
```

## 4. Run Database Migration

```bash
# Navigate to data directory
cd data

# Install sqlx-cli (if not already installed)
cargo install sqlx-cli --no-default-features --features postgres

# Create migration (already done)
# sqlx migrate add create_underlying_assets_futures

# Run migration
sqlx migrate run --database-url $DATABASE_URL
```

## 5. Populate Underlying Assets Table

```bash
# Run the population script
cargo run --bin populate_underlying_assets
```

## 6. Verify Database Setup

```bash
# Connect to database
psql $DATABASE_URL

# Check tables
\dt

# Check data
SELECT exchange, COUNT(*) as count 
FROM underlying_assets_futures 
WHERE is_active = true 
GROUP BY exchange;

# Show sample data
SELECT symbol, name, exchange, lot_size, tick_size 
FROM underlying_assets_futures 
WHERE is_active = true 
ORDER BY symbol 
LIMIT 10;

# Exit
\q
```

## Expected Results

After successful setup:
- Database `matrix_mind_trading` created
- Table `underlying_assets_futures` with ~231 records
- NSE and BSE futures underlying assets populated
- All assets marked as active

## Troubleshooting

### Connection Issues
```bash
# Check PostgreSQL status
brew services list | grep postgresql

# Start PostgreSQL if stopped
brew services start postgresql@15
```

### Permission Issues
```sql
-- Grant permissions if needed
GRANT ALL ON SCHEMA public TO matrix_mind_user;
GRANT ALL ON ALL TABLES IN SCHEMA public TO matrix_mind_user;
```

### Migration Issues
```bash
# Check migration status
sqlx migrate info --database-url $DATABASE_URL

# Revert last migration (if needed)
sqlx migrate revert --database-url $DATABASE_URL
```

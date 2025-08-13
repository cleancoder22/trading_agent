# Setup Guide - Matrix Mind Data Module

## 🎯 Goal
Get you from zero to fetching futures data in 5 minutes.

## 📋 Prerequisites

### 1. Kite Connect Account
- Open [Kite Connect](https://kite.trade/docs/connect/v3/)
- Create developer account
- Get your **API Key** and **API Secret**

### 2. Rust Installation
```bash
# Install Rust (if not already installed)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env

# Verify installation
cargo --version
```

## 🚀 Quick Setup

### Step 1: Clone & Navigate
```bash
cd /Users/roshank/Desktop/poc/trading_agent/data
```

### Step 2: Create Configuration
```bash
# Go to parent directory
cd ..

# Create .env file with your credentials
cat > .env << EOF
KITE_API_KEY=your_api_key_here
KITE_API_SECRET=your_api_secret_here
EOF
```

### Step 3: Build Project
```bash
cd data
cargo build
```

### Step 4: Authenticate
```bash
cargo run --bin auto_auth run
```
- Browser will open automatically
- Login with your Kite credentials
- Close browser when done

### Step 5: Fetch Data
```bash
cargo run --bin fo_instruments list
```

## ✅ Success!

You should see output like:
```
🎯 Futures Stocks (231 stocks)
===============================================

1. RELIANCE (RELIANCE INDUSTRIES LIMITED)
   📦 Lot Size: 250
   📈 Futures Contracts: 3
   📅 Expiries: 2025-07-31, 2025-08-28, 2025-09-30
```

## 🔧 Common Setup Issues

### Issue: "No access token"
**Solution**: Run authentication first
```bash
cargo run --bin auto_auth run
```

### Issue: "Build failed"
**Solution**: Update Rust and dependencies
```bash
rustup update
cargo clean
cargo build
```

### Issue: "API Key not found"
**Solution**: Check .env file location
```bash
# Must be in parent directory
ls -la ../.env
cat ../.env
```

### Issue: "Permission denied"
**Solution**: Check file permissions
```bash
chmod 644 ../.env
```

### Issue: "Network timeout"
**Solution**: Check internet connection and try again

## 📚 Next Steps

### Explore Commands
```bash
# Check authentication status
cargo run --bin auto_auth status

# Detailed futures view
cargo run --bin fo_instruments detailed

# Market statistics
cargo run --bin fo_instruments stats

# Debug mode
RUST_LOG=debug cargo run --bin fo_instruments list
```

### Daily Workflow
1. **Morning**: Check auth status
2. **Trade prep**: Fetch latest futures data
3. **Analysis**: Use data for trading decisions

### Understand the Data
- **231 futures stocks** available
- **672 total contracts** (multiple expiries per stock)
- **Lot sizes** vary by stock (important for position sizing)
- **3 expiry months** typically available (current, next, far)

## 🎯 What's Next?

Now that you have the data, you can:
- Build trading strategies
- Analyze market patterns
- Create screening tools
- Develop risk management systems

## 📞 Help & Support

### Documentation
- [README.md](./README.md) - Complete documentation
- [QUICK_REFERENCE.md](./QUICK_REFERENCE.md) - Command reference
- [TECHNICAL.md](./TECHNICAL.md) - Developer docs

### Troubleshooting
1. Check `.env` file exists and has correct credentials
2. Verify internet connection
3. Try re-authentication if token expired
4. Use debug logging for detailed errors

### Resources
- [Kite Connect API Docs](https://kite.trade/docs/connect/v3/)
- [Rust Book](https://doc.rust-lang.org/book/)
- [Cargo Guide](https://doc.rust-lang.org/cargo/)

---

**Ready to trade? 📈 Your futures data awaits!**

# Kite Connect API Response Structure

## 📊 **Instruments Endpoint**

### **API Details**
- **Endpoint**: `GET https://api.kite.trade/instruments`
- **Method**: GET
- **Authentication**: Required
- **Response Format**: CSV (text/csv)
- **Response Size**: ~7.2 MB (89,918 instruments)

### **Request Headers**
```http
Authorization: token {api_key}:{access_token}
X-Kite-Version: 3
```

### **Response Overview**
- **Format**: CSV with comma-separated values
- **Total Records**: 89,918 instruments
- **File Size**: 7,208,889 bytes (6.9 MB)
- **Content**: All tradeable instruments across NSE, BSE, MCX, etc.

## 📋 **CSV Structure**

### **Header Row**
```csv
instrument_token,exchange_token,tradingsymbol,name,last_price,expiry,strike,tick_size,lot_size,instrument_type,segment,exchange
```

### **Field Descriptions**

| Field | Type | Description | Example |
|-------|------|-------------|---------|
| `instrument_token` | Integer | Unique numerical ID for the instrument | `13623298` |
| `exchange_token` | Integer | Exchange-specific token | `53216` |
| `tradingsymbol` | String | Trading symbol/contract name | `NIFTY25JULFUT` |
| `name` | String | Full name of underlying asset | `"NIFTY"` |
| `last_price` | Float | Last traded price (0 if no recent trades) | `24500.50` |
| `expiry` | Date | Expiry date (YYYY-MM-DD, empty for equity) | `2025-07-31` |
| `strike` | Float | Strike price (for options, 0 for futures) | `0` |
| `tick_size` | Float | Minimum price movement | `0.1` |
| `lot_size` | Integer | Minimum quantity for trading | `75` |
| `instrument_type` | String | Contract type | `FUT`, `CE`, `PE`, `EQ` |
| `segment` | String | Market segment | `NFO-FUT`, `BFO-FUT`, `NSE` |
| `exchange` | String | Exchange name | `NFO`, `BFO`, `NSE` |

## 🎯 **Futures Contract Examples**

### **NSE Futures (NFO-FUT)**
```csv
13623298,53216,NIFTY25JULFUT,"NIFTY",0,2025-07-31,0,0.1,75,FUT,NFO-FUT,NFO
16410370,64103,NIFTY25AUGFUT,"NIFTY",0,2025-08-28,0,0.1,75,FUT,NFO-FUT,NFO
13568258,53001,NIFTY25SEPFUT,"NIFTY",0,2025-09-25,0,0.1,75,FUT,NFO-FUT,NFO
```

**Breakdown**:
- **NIFTY July Future**: Token `13623298`, expires `2025-07-31`, lot size `75`
- **NIFTY August Future**: Token `16410370`, expires `2025-08-28`, lot size `75`
- **NIFTY September Future**: Token `13568258`, expires `2025-09-25`, lot size `75`

### **BSE Futures (BFO-FUT)**
```csv
292126213,1141118,BANKEX25JULFUT,"BANKEX",0,2025-07-29,0,0.05,30,FUT,BFO-FUT,BFO
211672581,826846,BANKEX25AUGFUT,"BANKEX",0,2025-08-26,0,0.05,30,FUT,BFO-FUT,BFO
215681797,842507,BANKEX25SEPFUT,"BANKEX",0,2025-09-25,0,0.05,30,FUT,BFO-FUT,BFO
```

**Breakdown**:
- **BANKEX July Future**: Token `292126213`, expires `2025-07-29`, lot size `30`
- **BANKEX August Future**: Token `211672581`, expires `2025-08-26`, lot size `30`
- **BANKEX September Future**: Token `215681797`, expires `2025-09-25`, lot size `30`

### **Stock Futures Examples**
```csv
256265,1000,RELIANCE25JULFUT,"RELIANCE INDUSTRIES LIMITED",0,2025-07-31,0,0.05,250,FUT,NFO-FUT,NFO
256265,1001,RELIANCE25AUGFUT,"RELIANCE INDUSTRIES LIMITED",0,2025-08-28,0,0.05,250,FUT,NFO-FUT,NFO
131594498,513708,TCS25JULFUT,"TATA CONSULTANCY SERVICES LIMITED",0,2025-07-31,0,0.05,300,FUT,NFO-FUT,NFO
```

## 📊 **Market Segment Breakdown**

| Segment | Count | Description |
|---------|-------|-------------|
| `NFO-OPT` | 32,622 | NSE Options |
| `MCX-OPT` | 13,472 | MCX Commodity Options |
| `BSE` | 12,544 | BSE Equity |
| `CDS-OPT` | 11,624 | Currency Options |
| `NSE` | 7,974 | NSE Equity |
| `NCO-OPT` | 5,820 | NCO Options |
| `BFO-OPT` | 4,598 | BSE Options |
| `NFO-FUT` | 659 | **NSE Futures** ⭐ |
| `INDICES` | 207 | Index instruments |
| `CDS-FUT` | 135 | Currency Futures |
| `BFO-FUT` | 13 | **BSE Futures** ⭐ |

## 🎯 **Futures-Specific Data**

### **Total Futures Breakdown**
- **Total Futures Contracts**: 1,033
- **NSE Futures (NFO-FUT)**: 659 contracts
- **BSE Futures (BFO-FUT)**: 13 contracts
- **Currency Futures (CDS-FUT)**: 135 contracts
- **Commodity Futures**: 226 contracts

### **Contract Types in Futures**
- **Stock Futures**: Individual company stocks (RELIANCE, TCS, etc.)
- **Index Futures**: Market indices (NIFTY, BANKNIFTY, SENSEX)
- **Sector Futures**: Sectoral indices (BANKEX, FINNIFTY)

### **Expiry Patterns**
- **Monthly Contracts**: Current month, next month, far month
- **Expiry Dates**: Last Thursday of the month (typically)
- **Rolling**: New contracts added as old ones expire

## 🔧 **Parsing Logic**

### **Symbol Parsing Examples**

| Trading Symbol | Underlying | Expiry | Contract Type |
|----------------|------------|---------|---------------|
| `NIFTY25JULFUT` | `NIFTY` | `July 2025` | `Future` |
| `RELIANCE25JULFUT` | `RELIANCE` | `July 2025` | `Future` |
| `BANKNIFTY25JUL53000CE` | `BANKNIFTY` | `July 2025` | `Call Option` |
| `TCS25JUL3500PE` | `TCS` | `July 2025` | `Put Option` |

### **Pattern Recognition**
```regex
// Futures: {SYMBOL}{YYMMM}FUT
RELIANCE25JULFUT → RELIANCE (underlying)

// Options: {SYMBOL}{YYMMM}{STRIKE}{CE/PE}  
RELIANCE25JUL2800CE → RELIANCE (underlying)
```

## 💾 **Data Processing Pipeline**

### **1. Raw CSV Download**
```rust
let response = client
    .get("https://api.kite.trade/instruments")
    .header("Authorization", format!("token {}:{}", api_key, access_token))
    .send()
    .await?;

let csv_content = response.text().await?;
```

### **2. CSV Parsing**
```rust
let mut csv_reader = csv::Reader::from_reader(csv_content.as_bytes());
for result in csv_reader.records() {
    let record = result?;
    let instrument = Instrument {
        instrument_token: record[0].parse()?,
        tradingsymbol: record[2].to_string(),
        // ... other fields
    };
}
```

### **3. Futures Filtering**
```rust
let futures = instruments
    .iter()
    .filter(|i| 
        (i.segment == "NFO-FUT" || i.segment == "BFO-FUT") && 
        i.instrument_type == "FUT"
    )
    .collect();
```

### **4. Underlying Grouping**
```rust
// RELIANCE25JULFUT → RELIANCE
let underlying = tradingsymbol
    .find(char::is_numeric)
    .map(|pos| &tradingsymbol[..pos])
    .unwrap_or(&tradingsymbol);
```

## ⚠️ **Important Notes**

### **Rate Limits**
- **Instruments endpoint**: No specific rate limit
- **Generally refreshed**: Once daily (around 8:30 AM IST)
- **Size consideration**: 7MB download takes time

### **Data Characteristics**
- **last_price**: Often `0` for many instruments (no recent trades)
- **Index futures**: Have different lot sizes than stock futures
- **Expiry dates**: Follow exchange calendar, may vary for holidays
- **Token uniqueness**: `instrument_token` is globally unique

### **Filtering Considerations**
- **Active contracts**: Check expiry dates for current contracts
- **Liquidity**: Not all futures are actively traded
- **Strike prices**: Always `0` or empty for futures
- **Lot sizes**: Critical for position sizing calculations

## 🔄 **Real Usage Examples**

### **Get NIFTY Futures**
```rust
let nifty_futures: Vec<_> = instruments
    .iter()
    .filter(|i| 
        i.segment == "NFO-FUT" && 
        i.instrument_type == "FUT" &&
        i.tradingsymbol.starts_with("NIFTY")
    )
    .collect();
```

### **Get Current Month Contracts**
```rust
let current_month = "25JUL";
let current_futures: Vec<_> = instruments
    .iter()
    .filter(|i| 
        i.segment == "NFO-FUT" && 
        i.tradingsymbol.contains(current_month)
    )
    .collect();
```

### **Get Large Lot Size Stocks**
```rust
let large_lots: Vec<_> = instruments
    .iter()
    .filter(|i| 
        i.segment == "NFO-FUT" && 
        i.lot_size >= 1000
    )
    .collect();
```

---

**This structure enables building sophisticated futures trading systems with complete market coverage!** 🚀📈

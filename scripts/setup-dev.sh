#!/bin/bash

# Matrix Mind Docker Setup Script
# This script helps set up the development environment

set -e

echo "🚀 Setting up Matrix Mind development environment..."

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Function to print colored output
print_status() {
    echo -e "${BLUE}[INFO]${NC} $1"
}

print_success() {
    echo -e "${GREEN}[SUCCESS]${NC} $1"
}

print_warning() {
    echo -e "${YELLOW}[WARNING]${NC} $1"
}

print_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

# Check if Docker is installed
if ! command -v docker &> /dev/null; then
    print_error "Docker is not installed. Please install Docker first."
    exit 1
fi

# Check if Docker Compose is installed
if ! command -v docker-compose &> /dev/null && ! docker compose version &> /dev/null; then
    print_error "Docker Compose is not installed. Please install Docker Compose first."
    exit 1
fi

# Function to wait for service to be healthy
wait_for_service() {
    local service_name=$1
    local max_attempts=30
    local attempt=1
    
    print_status "Waiting for $service_name to be healthy..."
    
    while [ $attempt -le $max_attempts ]; do
        if docker-compose ps $service_name | grep -q "healthy"; then
            print_success "$service_name is healthy!"
            return 0
        fi
        
        if [ $attempt -eq $max_attempts ]; then
            print_error "$service_name failed to become healthy after $max_attempts attempts"
            return 1
        fi
        
        echo -n "."
        sleep 2
        ((attempt++))
    done
}

# Create environment file if it doesn't exist
if [ ! -f .env ]; then
    print_status "Creating .env file from template..."
    if [ -f data/.env.example ]; then
        cp data/.env.example .env
        print_success "Environment file created. Please update .env with your API keys."
    else
        print_warning "No .env.example found. Please create .env file manually."
    fi
fi

# Start services
print_status "Starting Matrix Mind services..."
docker-compose up -d

# Wait for services to be healthy
print_status "Waiting for services to start..."
sleep 10

# Check service status
print_status "Checking service health..."

if wait_for_service "timescaledb"; then
    print_success "TimescaleDB is running on port 5432"
else
    print_error "TimescaleDB failed to start properly"
fi

if wait_for_service "questdb"; then
    print_success "QuestDB is running on port 9000"
    print_status "QuestDB Web Console: http://localhost:9000"
else
    print_error "QuestDB failed to start properly"
fi

if wait_for_service "redis"; then
    print_success "Redis is running on port 6379"
else
    print_error "Redis failed to start properly"
fi

# Show service URLs
echo ""
print_success "🎉 Matrix Mind development environment is ready!"
echo ""
echo "📊 Service URLs:"
echo "   • QuestDB Web Console: http://localhost:9000"
echo "   • TimescaleDB: postgresql://matrix_user:matrix_password@localhost:5432/matrix_mind"
echo "   • Redis: redis://localhost:6379"
echo "   • Redis Commander: http://localhost:8081 (run with --profile dev-tools)"
echo ""
echo "🔧 Useful commands:"
echo "   • View logs: docker-compose logs -f [service_name]"
echo "   • Stop services: docker-compose down"
echo "   • Restart services: docker-compose restart"
echo "   • View status: docker-compose ps"
echo ""
echo "💡 Next steps:"
echo "   1. Update .env file with your API keys"
echo "   2. Navigate to data/ directory: cd data"
echo "   3. Run the Rust application: cargo run"
echo ""

# Optional: Run with dev tools
read -p "Do you want to start development tools (Redis Commander)? (y/n): " -n 1 -r
echo
if [[ $REPLY =~ ^[Yy]$ ]]; then
    print_status "Starting development tools..."
    docker-compose --profile dev-tools up -d redis-commander
    print_success "Redis Commander is available at http://localhost:8081"
fi

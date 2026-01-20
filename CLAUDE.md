# Envoy Dynamic Module Project

This project implements Envoy dynamic modules in Rust, including a distributed rate limiter.

## Project Structure

```
envoy-filter/
├── src/           # Rust implementation
├── spec/          # Fastbreak specifications
│   ├── fastbreak.toml
│   └── specs/
│       └── ratelimit.fbrk
├── k8s/           # Kubernetes manifests
└── Cargo.toml
```

## Development Workflow

This project uses **spec-first development**. The fastbreak specification (`spec/specs/ratelimit.fbrk`) is the authoritative source for the rate limiter's behavior.

### Before Making Changes

1. Update the `.fbrk` specification first
2. Validate with `fastbreak check spec/specs/`
3. Write failing tests
4. Implement the minimum code to pass
5. Verify spec alignment
6. Commit with signed commits

### Available Commands

- `/fastbreak` - Get help writing fastbreak specifications
- `/spec-first` - Follow the spec-first development workflow
- `/verify-spec` - Verify implementation matches specification

## Fastbreak Quick Reference

Fastbreak is a formal specification language. Key constructs:

- **Types**: `type Name = BaseType where constraint`
- **State**: `state Name { fields, invariants }`
- **Actions**: `action name(params) -> Return requires { } ensures { }`
- **Scenarios**: `scenario "name" { given { } when { } then { } }`
- **Properties**: `property "name" { always { } | eventually { } }`
- **Quality**: `quality category "name" { metric, target, applies_to }`

## Building and Testing

```bash
# Build the filter
cd envoy-filter
cargo build --release

# Run tests
cargo test

# Build Docker image
docker build -t envoy-filter:latest .

# Deploy to Kind
kind load docker-image envoy-filter:latest --name envoy-filter-test
kubectl apply -f k8s/
```

## Rate Limiter Architecture

The distributed rate limiter uses:

- **G-Counter CRDT** - Conflict-free replicated data type for distributed counting
- **UDP Gossip** - Peer-to-peer state synchronization
- **K8s Peer Discovery** - Automatic peer detection via Kubernetes API
- **Time Windows** - Rate limits reset after configurable windows

### Key Invariants (from spec)

1. Counter counts are always non-negative
2. Window durations match configuration
3. G-Counter merge is commutative, associative, and idempotent
4. System degrades gracefully if peer discovery fails

### Quality Requirements (from spec)

- p99 latency < 5ms for rate checks
- 99.9% availability
- Support 100K concurrent users
- Gossip convergence < 5 seconds

## Configuration

Rate limiter config (in Envoy filter_config):

```json
{
  "namespace": "default",
  "label_selector": "app=envoy",
  "gossip_port": 8472,
  "requests_per_window": 100,
  "window_seconds": 60,
  "auth_header": "authorization",
  "user_id_path": "sub"
}
```

## Commit Guidelines

- Always use signed commits: `git commit -S`
- Reference spec changes in commit messages
- Keep commits atomic and focused
- Run tests before committing

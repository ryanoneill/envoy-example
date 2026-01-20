# Specification Verification

This command verifies that the implementation aligns with the fastbreak specification.

## Verification Process

### 1. Load All Sources

Simultaneously examine:
- Specification files: `spec/specs/*.fbrk`
- Implementation files: `src/*.rs`

### 2. Type Verification

For each type in the spec:
- Find the corresponding Rust struct/enum
- Verify field names match
- Verify field types match (accounting for standard mappings)
- Check that refinement constraints are enforced

### 3. State Verification

For each state definition:
- Verify all fields exist in the implementation
- Check that invariants are maintained by all state-modifying code
- Verify no invariant violations are possible

### 4. Action Verification

For each action:
- Find the corresponding Rust function
- Verify preconditions (`requires`) are checked
- Verify postconditions (`ensures`) are satisfied
- Check error handling matches spec

### 5. Scenario Verification

For each scenario:
- Verify tests exist that cover the scenario
- Check that `alt` cases have test coverage
- Verify assertions match `then` clauses

## Standard Type Mappings

These differences are expected and don't constitute misalignment:

| Spec Type | Rust Type | Notes |
|-----------|-----------|-------|
| `String` | `String` or `SmolStr` | Optimization |
| `Int` | `i64`, `u64`, `usize` | Context-dependent |
| `List<T>` | `Vec<T>` | Standard collection |
| `Set<T>` | `HashSet<T>` | Standard collection |
| `Map<K,V>` | `HashMap<K,V>` | Standard collection |
| `Option<T>` | `Option<T>` | Direct mapping |
| `Result<T,E>` | `Result<T,E>` | Direct mapping |

## Verification Checklist

Run through this checklist:

- [ ] All spec types have Rust counterparts
- [ ] All spec enums have Rust counterparts with matching variants
- [ ] All spec state fields exist in implementation
- [ ] All spec actions have implementing functions
- [ ] All `requires` clauses are enforced (return error or panic if violated)
- [ ] All `ensures` clauses are satisfied (verified by tests)
- [ ] All invariants are maintained
- [ ] All scenarios have corresponding tests
- [ ] All `alt` cases have test coverage

## Documenting Discrepancies

If intentional differences exist between spec and code:

1. Document the discrepancy in the spec file as a comment
2. Explain why the difference exists
3. Get explicit approval before proceeding

Example:
```fbrk
// IMPLEMENTATION NOTE: In Rust, we use `Arc<RwLock<T>>` for thread-safety
// rather than the simple `T` shown here. The logical behavior is equivalent.
type SharedState = Map<UserId, Counter>
```

## Running Verification

```bash
# Manual verification (read spec and code side-by-side)
# For each type/action/scenario in spec, find and verify implementation

# Run tests to verify behavioral alignment
cargo test --quiet

# Check for any panics in requires/ensures enforcement
cargo test -- --nocapture 2>&1 | grep -i "requires\|ensures\|invariant"
```

## Common Issues

1. **Missing field** - Spec has field, code doesn't
   - Add field to code, or remove from spec with justification

2. **Type mismatch** - Field types don't align
   - Fix code to match spec, or document why different

3. **Missing invariant check** - Invariant not enforced
   - Add validation code, or document why safe to skip

4. **Untested scenario** - Scenario has no test
   - Add test covering the scenario

5. **Alt case uncovered** - Alternative flow has no test
   - Add test for the edge case

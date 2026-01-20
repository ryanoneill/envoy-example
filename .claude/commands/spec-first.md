# Spec-First Development Workflow

This command guides you through the spec-first TDD workflow when implementing new features or making changes.

## Core Principle

**Never write implementation code before updating the spec.**

The `.fbrk` specification files are the authoritative source. Code follows specs, not the other way around.

## Workflow Steps

### 1. Update Specification First

Before writing any code, update the relevant `.fbrk` file:

```bash
# Location of specs
spec/specs/*.fbrk
```

Add or modify:
- Type definitions for new data structures
- State fields and invariants
- Action contracts (requires/ensures)
- Scenarios covering the new behavior
- Quality requirements if applicable

### 2. Validate the Specification

Run the fastbreak checker to ensure syntax is correct:

```bash
# If fastbreak CLI is installed
fastbreak check spec/specs/

# Or using cargo if in the fastbreak project
cargo run -- check spec/specs/
```

Fix any syntax errors before proceeding.

### 3. Write Failing Tests

Write tests that exercise the new functionality. Tests should fail initially because the implementation doesn't exist yet.

```bash
cargo test --quiet
```

Document which tests are expected to fail and why.

### 4. Implement Minimum Code

Write the minimum code necessary to make the tests pass:
- Follow the types defined in the spec
- Implement the contracts (preconditions and postconditions)
- Maintain the invariants

### 5. Run Full Test Suite

Ensure all tests pass:

```bash
cargo test --quiet
```

### 6. Verify Spec Alignment

Confirm the implementation matches the specification:
- Types match field-by-field
- Enums match variant-by-variant
- Contracts are enforced
- Invariants hold

### 7. Commit with Signature

```bash
git commit -S -m "Description of changes

- Spec: what was added/changed in .fbrk files
- Impl: what code was added/changed
- Tests: what test coverage was added

Co-Authored-By: Claude <noreply@anthropic.com>"
```

## Anti-Patterns to Avoid

- **Implementing before specifying** - Always spec first
- **Skipping spec validation** - Syntax errors compound
- **Writing implementation before tests** - Tests define success criteria
- **Large unfocused commits** - Keep changes atomic and traceable
- **Skipping verification** - Spec-code drift causes bugs

## Quick Reference

| Step | Command | Purpose |
|------|---------|---------|
| 1 | Edit `.fbrk` files | Define behavior formally |
| 2 | `fastbreak check` | Validate syntax |
| 3 | Write tests | Define success criteria |
| 4 | Implement | Make tests pass |
| 5 | `cargo test` | Verify implementation |
| 6 | Review | Check spec alignment |
| 7 | `git commit -S` | Record changes |

## When to Use This Workflow

Use spec-first development for:
- New features
- Behavior changes
- API modifications
- Bug fixes that change contracts
- Refactoring that affects invariants

You may skip the full workflow for:
- Documentation-only changes
- Non-behavioral refactoring (same contracts)
- Test-only additions
- Configuration changes

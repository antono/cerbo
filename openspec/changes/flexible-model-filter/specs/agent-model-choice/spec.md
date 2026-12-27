# Spec Delta

## ADDED Requirements

### Requirement: Flexible model search

The model choice SHALL filter its options by every word of the query in any
order and any case, matching words, word prefixes, substrings, joined words
and fuzzy subsequences across the option's name, id and hint, and order the
results with the closest matches first.

#### Scenario: Service and model in any order
- **WHEN** the list has `OpenCode Go / DeepSeek V4.1 Flash` with id
  `opencode-go/deepseek-v4.1-flash` and the person types `go deepseek` or
  `deeps go`
- **THEN** that model is listed, before any looser match from another service

#### Scenario: Other services
- **WHEN** the person types `router deep` or `go claude`
- **THEN** the OpenRouter DeepSeek or OpenCode Go Claude models are listed

#### Scenario: Typo and joined words
- **WHEN** the person types `deepsek go` or `gpt5`
- **THEN** the fuzzy match finds OpenCode Go DeepSeek, or `gpt5` finds `gpt-5`

#### Scenario: Filter on a phone
- **WHEN** the person types `go deeps` in the model picker on a phone
- **THEN** the matching DeepSeek model is on screen to tap

# Dependency Health Report (`webapp`)

- **Automated PR mode (`auto_pr`)**: `disabled (report-only default)`
- **Cooldown**: `5` day(s) | **Tracked items**: `25` | **Updates available**: `14` | **Safe update candidates**: `4`

| Ecosystem | Package | Current Spec | Latest | Bump | Age (d) | License | Source |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- | :--- |
| `pypi` | `requests` | `>=2.28,<3` | `2.32.3` | `minor` | 30 | Apache-2.0 | `pyproject.toml` |
| `pypi` | `Flask` | `==3.0.0` | `3.0.1` | `patch` | 40 | BSD-3-Clause | `pyproject.toml` |
| `pypi` | `PyYAML` | `==6.0.1` | `6.0.2` | `patch` | 3 | MIT | `pyproject.toml` |
| `pypi` | `left-pad` | `==1.3.0` | `1.3.1` | `patch` | 100 | **BLOCKED (GPL-3.0-only)** | `pyproject.toml` |
| `pypi` | `rich` | `*` | `13.7.1` | `unknown` | 100 | MIT | `pyproject.toml` |
| `pypi` | `badname` | `==1.0.0` | `1.0.0` | `up-to-date` | 50 | - | `pyproject.toml` |
| `pypi` | `pytest` | `==8.0.0` | `8.3.0` | `minor` | 60 | MIT | `pyproject.toml` |
| `pypi` | `mypy` | `*` | `1.9.0-beta1` | `prerelease` | 20 | MIT | `pyproject.toml` |
| `pypi` | `playwright` | `>=1.40` | `1.41.0` | `minor` | 10 | Apache-2.0 | `pyproject.toml` |
| `pypi` | `sphinx` | `>=7` | `7.2.6` | `unknown` | 20 | BSD — Übung | `pyproject.toml` |
| `platformio` | `knolleary/PubSubClient` | `2.8` | `2.8.0` | `up-to-date` | 50 | **BLOCKED (GPL-3.0-only / OR)** | `platformio.ini` |
| `platformio` | `m5stack/M5Unified` | `0.1.6` | `0.2.0` | `minor` | 12 | MIT | `platformio.ini` |
| `platformio` | `bblanchon/ArduinoJson` | `7.0.4` | `7.1.0` | `minor` | 2 | MIT | `platformio.ini` |
| `npm` | `zod` | `3.22.0` | `3.22.4` | `patch` | 30 | MIT | `package.json` |
| `npm` | `express` | `4.18.2` | `4.19.2` | `minor` | 25 | MIT | `services/api/package.json` |
| `npm` | `react` | `^18.2.0` | `18.3.1` | `minor` | 60 | MIT | `web/package.json` |
| `npm` | `left-pad` | `1.3.0` | `1.3.1` | `patch` | 500 | MIT | `web/package.json` |
| `npm` | `vite` | `~5.0.0` | `5.4.0` | `minor` | 10 | MIT | `web/package.json` |
| `pypi` | `platformio` | `==6.1.15` | `6.2.0` | `minor` | 20 | Apache-2.0 | `.github/workflows/ci.yml` |
| `github-actions` | `actions/checkout` | `v7` | `unknown` | `unknown` | - | - | `.github/workflows/ci.yml` |
| `github-actions` | `actions/setup-python` | `v7` | `unknown` | `unknown` | - | - | `.github/workflows/ci.yml` |
| `github-actions` | `actions/setup-node` | `v4` | `unknown` | `unknown` | - | - | `.github/workflows/ci.yml` |
| `github-actions` | `org/repo/path` | `v1.2.3` | `unknown` | `unknown` | - | - | `.github/workflows/ci.yml` |
| `pypi` | `platformio` | `==6.2.0` | `6.2.0` | `up-to-date` | 20 | Apache-2.0 | `.github/workflows/release.yaml` |
| `github-actions` | `actions/checkout` | `v7` | `unknown` | `unknown` | - | - | `.github/workflows/release.yaml` |


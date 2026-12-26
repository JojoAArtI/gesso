# Security

Please report problems privately: on GitHub, open the **Security** tab and choose **Report a vulnerability**. That goes for harmful UIs on the community list too.

These count as vulnerabilities:

- A UI doing something its accepted permissions don't cover
- A UI reaching an address that isn't in its `network` list
- A UI reading another UI's settings or files outside its folder
- A package writing outside its own folder when installed
- Gesso running a command or opening a file that a UI chose

How UIs are limited, and what the limits don't cover, is in [docs/PLAN.md](docs/PLAN.md#trusting-strangers-uis).

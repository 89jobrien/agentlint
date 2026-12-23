---
name: deploy
description: Deploy the current branch to staging and verify health checks.
---

Run the deploy pipeline for the current branch, then poll the staging health endpoint until it reports ready.

- Stop and report if the pipeline fails.
- Include the deployed commit SHA in the summary.

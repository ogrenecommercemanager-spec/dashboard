# TB-01.5 production controls exercise

Use the `oem-production` project and a dedicated authenticated Cloud Run service named `oem-production-probe` in `us-east1`. The probe has no database connection, merchant data, or business endpoints. Use request-based billing, zero minimum instances, and a maximum of one instance for the exercise. Verify the production budget and name its owner before provisioning.

## Approve and configure the release gate

1. A repository administrator creates the `production` GitHub environment in `ogrenecommercemanager-spec/dashboard`, restricts deployment branches to `main`, configures a required operator reviewer, and disables administrator bypass. Enable prevention of self-review when a separate authorized operator is available. Record who dispatches and who approves the run.
2. Review `.github/workflows/production-probe-release.yml` before merging it. It dispatches manually, requests an OIDC token only inside the `production` environment job, and updates the existing probe by reviewed digest. It assigns a candidate tag with zero default traffic and checks the tagged revision's image before recording the workflow commit and candidate revision.
3. After operator review, create the production Workload Identity Federation pool `oem-production-github` and provider `github` in project number `441279606357`. Use issuer `https://token.actions.githubusercontent.com`, map `google.subject=assertion.sub`, and require this provider condition:

   ```text
   assertion.repository_owner_id == '322921974' &&
   assertion.repository_id == '1468069480' &&
   assertion.ref == 'refs/heads/main' &&
   assertion.sub == 'repo:ogrenecommercemanager-spec/dashboard:environment:production' &&
   assertion.workflow_ref == 'ogrenecommercemanager-spec/dashboard/.github/workflows/production-probe-release.yml@refs/heads/main'
   ```

   Grant `roles/iam.workloadIdentityUser` on the probe deployer service account to `principal://iam.googleapis.com/projects/441279606357/locations/global/workloadIdentityPools/oem-production-github/subject/repo:ogrenecommercemanager-spec/dashboard:environment:production`. Confirm the provider condition and protected environment before binding the identity.

The repository is public. The repository owner session was used to create the [production environment](https://github.com/ogrenecommercemanager-spec/dashboard/settings/environments/30775008450/edit). GitHub confirmed the exact `main` branch rule and displayed `ogrenecommercemanager-spec` as the required reviewer with administrator bypass disabled. Self-review prevention remains off pending a separate operator. The workflow and production federation remain pending operator review. If a rule needs correction, edit the environment settings before enabling or running the production workflow.

## Production permissions for operator review

| Principal | Access for the exercise |
| --- | --- |
| `oem-production-probe-deployer` | Federated workflow identity. Cloud Run Developer scoped to the probe service after operator bootstrap, Service Account User scoped to the probe runtime identity, and Artifact Registry Reader scoped to the probe image repository. |
| `oem-production-probe-runtime` | Cloud Run runtime identity. Secret Manager Secret Accessor on `oem-production-probe-check` only. |
| OEM operator | Reviews the gate and IAM changes, bootstraps the service after approval, and uses authenticated access to verify the probe and read deployment logs. |

The operator creates a dummy secret and pins its version in the service configuration. The probe's readiness check reports whether the expected dummy value is available without returning or logging the value. The reviewer approves the exact image, runtime identity and secret reference because deployment access can change which code runs with the runtime identity.

Build the Rust/Axum service in `infra/production-probe` from the reviewed commit, label the image with that source SHA, and publish it as `us-east1-docker.pkg.dev/oem-production/oem-production-probe/secret-probe`. Record the build run and digest. The operator bootstraps the service with that immutable image using authenticated invocations, `oem-production-probe-runtime`, and the pinned mount `/var/run/oem-probe/check=oem-production-probe-check:1`. Configure an HTTP startup probe on `/readyz`. After the deployment workflow creates a zero-default-traffic candidate, verify its tagged URL through an authorized operator session. Promote traffic separately if the operator approves the verified candidate.

The operator approved the initial bootstrap on December 14, 2026. Both probe service accounts, version `1` of `oem-production-probe-check`, and the immutable-tag Docker repository `oem-production-probe` in `us-east1` were created. Resource policy readbacks verified only these three bindings:

- `roles/secretmanager.secretAccessor` on the dummy secret for `oem-production-probe-runtime`.
- `roles/iam.serviceAccountUser` on the runtime service account for `oem-production-probe-deployer`.
- `roles/artifactregistry.reader` on the probe image repository for `oem-production-probe-deployer`.

Project policy readback showed neither probe account has a direct project-level grant. The controls exercise still requires service bootstrap, service-scoped deployment access, and reviewed production federation. To reverse the bootstrap access, remove the three resource bindings and disable the dummy secret version if it is unused.

## Acceptance and rollback

- Dispatch a release and verify it waits for operator approval before it authenticates to Google Cloud. Approve only the reviewed digest. Verify the authenticated probe passes and anonymous requests are denied.
- From the staging identity, verify Cloud Run update and invocation rights on the actual probe service and secret access on the actual dummy secret are denied. Verify the production deployer has no direct Secret Manager read grant.
- Record the GitHub run and approver, GCP Cloud Audit Logs deployment actor and timestamp, source commit, image digest, and serving revision. Keep approval and audit evidence together in the verification log.
- For rollback, route traffic to the previous verified revision when available. To disable the initial probe, an operator can restrict its ingress and remove its invoker grants. Disable the production federation provider or remove its deployer binding to stop workflow deployments. Revoke the runtime's secret access when the exercise is finished.

References: [GitHub environment protection](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments) and [Google Cloud deployment federation](https://docs.cloud.google.com/iam/docs/workload-identity-federation-with-deployment-pipelines).

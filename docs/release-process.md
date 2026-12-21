# Reviewed changes and publication

1. Start a focused branch from current main. Run `./check.sh` locally. Include a failing example and its passing result for a bug fix. Use disposable worlds to verify upgrades, interrupted saves and fallback recovery. Keep personal data and internal notes out of the public diff.
2. Open a pull request against main. The Check workflow runs the full gate with read-only repository access. Do not use skip directives. The maintainer records an independent review of the highest-risk changes before merging. Use a separate review pass with fresh context. Give the reviewer the expected behaviour, relevant changes and focused tests. Record the revision, scope, findings and how each was resolved. Resolve all conversations and refresh the review for changed risks. GitHub enforces the up-to-date check and resolved threads. The maintainer verifies the review evidence without requiring another GitHub account.
3. Merge through GitHub after the required check succeeds. Record the merged commit. Build the release from that revision, check the version and verify the package hashes. Test installation, upgrade, a saved world and recovery on the intended platforms. Document any limits. Stop on possible data loss.
4. Obtain explicit maintainer approval for the version, commit, artefact hashes and destinations. A merge does not authorise a release.

## Independent decisions

- **Native builds.** Dispatch Native packages on main to create candidate artefacts. Check its run ID, revision, target selection and signatures. A successful dry run leaves downloads unchanged.
- **Installer downloads.** Dispatch Publish native installers on main using that successful run ID. Confirm the production destination and revision before the owner approves the installers environment. If main advanced, rebuild and recheck. Verify the downloads after publication.
- **Release and updates.** Create the approved version tag and GitHub release from the verified commit. Verify downloaded files against the reviewed hashes. Update the apt repository and Android distribution only within their separately approved scope. Verify signed metadata, versions and installed upgrades for each.
- **Websites.** Coordinate timing with the site operator. Dispatch Deploy manually on main. Check the revision and obtain approval for the production environment. Verify both the public site and an existing offline save after deployment. Never use website deployment as a side effect of shipping game updates.

The repository owner can approve a manual publication they requested. The pre-merge review remains a separate step. GitHub environment approvals cover the two named workflows. External package channels also need the documented release sign-off.

If verification fails, stop the affected channel and keep the previous artefacts available. Use a reviewed revert or corrective pull request, then repeat the checks. Never rewrite a published tag or main history.

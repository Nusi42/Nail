/**
 * How releases are named and linked: the tag of a version and its release
 * page. The release scripts (`./release.mjs`) create the tags and pages;
 * the About window (`ui/src/features/system/about.ts`) links to them. No
 * imports, so the UI bundle can take it as it is.
 */

/**
 * The release tag of `version` (`v0.8.14`).
 *
 * @param {string} version
 * @returns {string}
 */
export function releaseTag(version) {
  return `v${version}`;
}

/**
 * The version's release page.
 *
 * @param {string} repository
 * @param {string} version
 * @returns {string}
 */
export function releasePage(repository, version) {
  return `${repository}/releases/tag/${releaseTag(version)}`;
}

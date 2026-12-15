import Foundation

/// What mac/scripts/build.sh wrote into Info.plist about this build. Outside a
/// built bundle (tests, the command line) only the version is known.
public enum BuildInfo {
    private static var info: [String: Any] { Bundle.main.infoDictionary ?? [:] }

    /// CFBundleShortVersionString.
    public static var version: String {
        let number = info["CFBundleShortVersionString"] as? String ?? "?"
        guard let label = info["HohoReleaseLabel"] as? String, !label.isEmpty else { return number }
        return number + " " + label
    }
    /// When it was built, as build.sh writes it (HohoBuildTime).
    public static var time: String? { info["HohoBuildTime"] as? String }
    /// The commit it was built from, with a note when the tree was not clean (HohoBuildCommit).
    public static var commit: String? { info["HohoBuildCommit"] as? String }
    /// The main checkout of the source it was built from (HohoSourceRoot);
    /// left out of releases, so only a copy built on this Mac has it.
    public static var sourceRoot: String? { info["HohoSourceRoot"] as? String }

    /// One line for the input menu: "0.1.0 · 2026-12-02 23:10 · f710190".
    public static var description: String {
        [version, time, commit].compactMap { $0 }.joined(separator: " · ")
    }
}

import Foundation

@main
struct AppUnitTests {
    static func main() async {
        do {
            try testLocalization()
            try testKeychainHelper()
            try await testControllerOfflineErrorState()
            print("SWIFT_UNIT_TESTS_OK (3/3)")
        } catch {
            fputs("SWIFT_UNIT_TESTS_FAILED: \(error)\n", stderr)
            exit(1)
        }
    }

    private static func testLocalization() throws {
        guard L10n.t("tab.gateway", "en") == "Gateway",
              L10n.t("tab.gateway", "fr") == "Passerelle",
              L10n.t("onb.title", "fr").contains("KOINO"),
              L10n.t("models.unrestricted", "en").contains("abliterated") else {
            throw TestErr("Localization assertion failed")
        }
        print("OK testLocalization")
    }

    private static func testKeychainHelper() throws {
        let acct = "koino_unit_\(ProcessInfo.processInfo.processIdentifier)"
        defer { _ = KeychainHelper.deleteSecret(account: acct) }
        guard KeychainHelper.saveSecret(account: acct, value: "hf_dummy_unit_test_value_1234") else {
            throw TestErr("Keychain save failed")
        }
        guard KeychainHelper.hasSecret(account: acct) else {
            throw TestErr("Keychain lookup failed")
        }
        guard KeychainHelper.deleteSecret(account: acct), !KeychainHelper.hasSecret(account: acct) else {
            throw TestErr("Keychain delete failed")
        }
        print("OK testKeychainHelper")
    }

    @MainActor
    private static func testControllerOfflineErrorState() async throws {
        let ctrl = StudioController(controlPort: 59996, autoPoll: false, autoStartDaemon: false)
        ctrl.taskError = "Persistent test error"
        await ctrl.refresh()
        guard ctrl.taskError == "Persistent test error", !ctrl.daemonReachable else {
            throw TestErr("refresh() cleared taskError or misreported daemonReachable")
        }
        ctrl.taskError = nil
        print("OK testControllerOfflineErrorState")
    }
}

struct TestErr: Error, CustomStringConvertible {
    let description: String
    init(_ msg: String) { self.description = msg }
}

import CoffeeCanCore
import Foundation

/// Development stand-in for real sign-in.
///
/// Reads the token file the Rust CLI writes (`coffeecan auth`) and refreshes
/// it with the OAuth client in `credentials.json`, both under
/// `~/.config/coffee-can`. The real app signs in itself and keeps tokens in
/// the keychain; nothing here ships.
public final class DevTokens: AccessTokens, @unchecked Sendable {
    private let directory: URL
    private let lock = NSLock()

    public init() {
        // The iPhone simulator can read the Mac's files, given the path:
        // launch with SIMCTL_CHILD_COFFEECAN_DEV_DIR=$HOME/.config/coffee-can.
        if let given = ProcessInfo.processInfo.environment["COFFEECAN_DEV_DIR"] {
            directory = URL(fileURLWithPath: given)
        } else {
            #if os(macOS)
            directory = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config/coffee-can")
            #else
            directory = FileManager.default.temporaryDirectory.appendingPathComponent("coffee-can-dev")
            #endif
        }
    }

    /// The spreadsheet the CLI last created or selected.
    public func currentSpreadsheetID() -> String? {
        (try? json("current-sheet.json"))?["id"] as? String
    }

    public var cacheDirectory: String {
        directory.appendingPathComponent("cache-swift").path
    }

    private func json(_ name: String) throws -> [String: Any] {
        let data = try Data(contentsOf: directory.appendingPathComponent(name))
        return (try JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
    }

    public func accessToken() throws -> String {
        lock.lock()
        defer { lock.unlock() }
        guard var stored = try? json("token.json") else {
            throw CoffeeCanError.Auth(message: "Not signed in. Run `coffeecan auth` first.")
        }
        let expires = (stored["expires_at"] as? NSNumber)?.doubleValue ?? 0
        if expires < Date().timeIntervalSince1970 + 60 {
            let refreshed = try refresh(refreshToken: stored["refresh_token"] as? String ?? "")
            stored["access_token"] = refreshed.token
            stored["expires_at"] = Int(Date().timeIntervalSince1970) + refreshed.lifetime
            let data = try JSONSerialization.data(withJSONObject: stored, options: [.prettyPrinted])
            try data.write(to: directory.appendingPathComponent("token.json"), options: [.atomic])
        }
        guard let token = stored["access_token"] as? String else {
            throw CoffeeCanError.Auth(message: "The token file has no access token.")
        }
        return token
    }

    private func refresh(refreshToken: String) throws -> (token: String, lifetime: Int) {
        guard let client = (try? json("credentials.json"))?["installed"] as? [String: Any],
              let endpoint = (client["token_uri"] as? String).flatMap(URL.init(string:)) else {
            throw CoffeeCanError.Auth(message: "credentials.json is missing or is not a Desktop app client.")
        }
        var request = URLRequest(url: endpoint)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        var form = URLComponents()
        form.queryItems = [
            URLQueryItem(name: "client_id", value: client["client_id"] as? String),
            URLQueryItem(name: "client_secret", value: client["client_secret"] as? String),
            URLQueryItem(name: "refresh_token", value: refreshToken),
            URLQueryItem(name: "grant_type", value: "refresh_token"),
        ]
        request.httpBody = form.percentEncodedQuery?.data(using: .utf8)

        // The core calls this from a background thread and expects an answer,
        // so the request is made to finish before returning.
        let done = DispatchSemaphore(value: 0)
        var outcome: Result<Data, Error> = .failure(URLError(.unknown))
        URLSession.shared.dataTask(with: request) { data, _, error in
            outcome = data.map { .success($0) } ?? .failure(error ?? URLError(.badServerResponse))
            done.signal()
        }.resume()
        done.wait()

        switch outcome {
        case .failure(let error):
            throw CoffeeCanError.Network(message: error.localizedDescription)
        case .success(let data):
            let body = (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
            guard let token = body["access_token"] as? String else {
                throw CoffeeCanError.Auth(message: "Google did not renew the sign-in. Run `coffeecan auth` again.")
            }
            return (token, (body["expires_in"] as? NSNumber)?.intValue ?? 3600)
        }
    }
}

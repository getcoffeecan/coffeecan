// Google sign-in for the Mac and iPhone apps.
//
// OAuth for installed apps with PKCE (RFC 8252). With an iOS-type client (no
// secret), which is what the App Store builds bundle, both apps use the system
// sign-in sheet and the client's own URL scheme. A Mac build from source with
// a Desktop-type client waits for Google's redirect on a loopback port. The only scope asked for is
// `drive.file`: files this app created, nothing else in the user's Drive.
// The refresh token is kept in the keychain and nowhere else.

import CoffeeCanCore
import CryptoKit
import Foundation
import Security
import AuthenticationServices
#if os(macOS)
import AppKit
import Network
#else
import UIKit
#endif

/// The OAuth client this build signs in with. The repository contains none:
/// a release build bundles `credentials.json`; a Mac build from source reads the
/// developer's own from `~/.config/coffee-can/credentials.json`. The iPhone
/// app needs an iOS-type client (no secret) in the same Google Cloud project.
struct GoogleClient {
    let id: String
    /// Desktop-type clients have one. Google does not treat it as a secret.
    let secret: String?
    let authEndpoint = "https://accounts.google.com/o/oauth2/v2/auth"
    let tokenEndpoint = "https://oauth2.googleapis.com/token"
    static let scope = "https://www.googleapis.com/auth/drive.file"

    static func load() -> GoogleClient? {
        var candidates = [Bundle.main.url(forResource: "credentials", withExtension: "json")]
        #if os(macOS)
        candidates.append(FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config/coffee-can/credentials.json"))
        #endif
        for url in candidates.compactMap({ $0 }) {
            guard let data = try? Data(contentsOf: url),
                  let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { continue }
            let client = (json["installed"] as? [String: Any]) ?? json
            if let id = client["client_id"] as? String, !id.isEmpty {
                return GoogleClient(id: id, secret: client["client_secret"] as? String)
            }
        }
        return nil
    }
}

enum SignInError: LocalizedError {
    case noClient
    case cancelled
    case refused(String)
    case missingPermission
    case network(String)

    var errorDescription: String? {
        switch self {
        case .noClient:
            Device.touch
                ? "This build has no Google client ID. Save an iOS OAuth client as apple/iOS/credentials.json and build again."
                : "This build has no Google client ID. Save a Desktop app OAuth client as ~/.config/coffee-can/credentials.json."
        case .cancelled:
            "Sign-in was not completed."
        case .refused(let reason):
            "Google did not complete the sign-in (\(reason))."
        case .missingPermission:
            "Coffee Can needs permission to use the spreadsheet it creates. Sign in again and leave that box ticked."
        case .network(let reason):
            reason
        }
    }
}

/// The refresh token, in the login keychain.
enum Keychain {
    private static let service = "app.coffeecan"
    private static let account = "google-refresh-token"

    private static var query: [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: account]
    }

    static func save(_ token: String) {
        SecItemDelete(query as CFDictionary)
        var item = query
        item[kSecValueData] = Data(token.utf8)
        SecItemAdd(item as CFDictionary, nil)
    }

    static func load() -> String? {
        var lookup = query
        lookup[kSecReturnData] = true
        lookup[kSecMatchLimit] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func delete() {
        SecItemDelete(query as CFDictionary)
    }
}

#if os(macOS)
/// Waits on 127.0.0.1 for Google's redirect after the user signs in.
private final class LoopbackReceiver: @unchecked Sendable {
    private let listener: NWListener
    private let queue = DispatchQueue(label: "app.coffeecan.signin")
    private var finish: ((Result<[String: String], Error>) -> Void)?

    init() throws {
        let parameters = NWParameters.tcp
        // Loopback only: nothing off this machine can reach the listener.
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
    }

    /// Starts listening and returns the port once it is known.
    func start() async throws -> UInt16 {
        try await withCheckedThrowingContinuation { continuation in
            // The handler runs on `queue` only, so this flag needs no lock.
            final class Once: @unchecked Sendable { var done = false }
            let once = Once()
            listener.stateUpdateHandler = { [listener] state in
                guard !once.done else { return }
                switch state {
                case .ready:
                    once.done = true
                    continuation.resume(returning: listener.port?.rawValue ?? 0)
                case .failed(let error):
                    once.done = true
                    continuation.resume(throwing: error)
                default:
                    break
                }
            }
            listener.newConnectionHandler = { [weak self] connection in self?.handle(connection) }
            listener.start(queue: queue)
        }
    }

    /// The query parameters of the redirect, once it arrives.
    func redirect() async throws -> [String: String] {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                queue.async { self.finish = { continuation.resume(with: $0) } }
            }
        } onCancel: {
            queue.async { self.complete(.failure(SignInError.cancelled)) }
        }
    }

    func stop() {
        listener.cancel()
    }

    private func complete(_ result: Result<[String: String], Error>) {
        finish?(result)
        finish = nil
    }

    private func handle(_ connection: NWConnection) {
        connection.start(queue: queue)
        connection.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { [weak self] data, _, _, _ in
            let request = data.flatMap { String(data: $0, encoding: .utf8) } ?? ""
            // "GET /?code=...&state=... HTTP/1.1"
            let target = request.split(separator: " ").dropFirst().first.map(String.init) ?? ""
            let items = URLComponents(string: "http://127.0.0.1\(target)")?.queryItems ?? []
            let parameters = Dictionary(items.compactMap { item in item.value.map { (item.name, $0) } }) { first, _ in first }
            // Browsers also ask for /favicon.ico; only the redirect carries these.
            let isRedirect = parameters["code"] != nil || parameters["error"] != nil
            let page = isRedirect
                ? "<html><body style='font: 16px -apple-system; margin: 4em'><h2>You're signed in.</h2><p>You can close this tab and return to Coffee Can.</p></body></html>"
                : ""
            let response = "HTTP/1.1 \(isRedirect ? "200 OK" : "404 Not Found")\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: \(page.utf8.count)\r\nConnection: close\r\n\r\n\(page)"
            connection.send(content: Data(response.utf8), completion: .contentProcessed { _ in connection.cancel() })
            if isRedirect {
                self?.complete(.success(parameters))
            }
        }
    }
}

#endif

/// Shows the system sign-in sheet and waits for Google's redirect to the
/// client's own URL scheme.
@MainActor
private final class SignInSheet: NSObject, ASWebAuthenticationPresentationContextProviding {
    private var session: ASWebAuthenticationSession?

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        #if os(macOS)
        return NSApplication.shared.keyWindow ?? NSApplication.shared.windows.first ?? ASPresentationAnchor()
        #else
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first { $0.isKeyWindow } ?? ASPresentationAnchor()
        #endif
    }

    /// The query parameters of the redirect, once it arrives.
    func redirect(from page: URL, scheme: String) async throws -> [String: String] {
        try await withCheckedThrowingContinuation { continuation in
            let session = ASWebAuthenticationSession(url: page, callbackURLScheme: scheme) { url, error in
                if let url {
                    let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
                    continuation.resume(returning: Dictionary(items.compactMap { item in item.value.map { (item.name, $0) } }) { first, _ in first })
                } else if let error = error as? ASWebAuthenticationSessionError, error.code == .canceledLogin {
                    continuation.resume(throwing: SignInError.cancelled)
                } else {
                    continuation.resume(throwing: SignInError.refused(error?.localizedDescription ?? "no reply"))
                }
            }
            session.presentationContextProvider = self
            // The browser's own Google sign-in is reused when there is one.
            session.prefersEphemeralWebBrowserSession = false
            self.session = session
            if !session.start() {
                continuation.resume(throwing: SignInError.refused("the sign-in page could not be opened"))
            }
        }
    }
}

/// One signed-in Google account. Hands the core access tokens, refreshing
/// them from the keychain's refresh token when they expire.
final class GoogleSession: AccessTokens, @unchecked Sendable {
    private let client: GoogleClient
    private let lock = NSLock()
    private var refreshToken: String
    private var accessTokenValue: String?
    private var expires = Date.distantPast

    private init(client: GoogleClient, refreshToken: String) {
        self.client = client
        self.refreshToken = refreshToken
    }

    /// The session left by an earlier sign-in, if there is one.
    static func restore() -> GoogleSession? {
        guard let client = GoogleClient.load(), let token = Keychain.load() else { return nil }
        return GoogleSession(client: client, refreshToken: token)
    }

    /// Opens the browser for the user to sign in and waits for the answer.
    /// `page` is handed the address of Google's page when it is opened in the user's own browser, so that
    /// the app can offer it to be opened somewhere else: another browser, or another profile of the same one.
    static func signIn(page: (@MainActor @Sendable (URL) -> Void)? = nil) async throws -> GoogleSession {
        let session = try await authorize(picking: false, account: nil, page: page).session
        session.keep()
        return session
    }

    /// Google's file picker: the same page as signing in, followed by a list of the user's spreadsheets to
    /// choose from. What is chosen comes within the app's reach, which is how a spreadsheet that somebody
    /// else shared with the user can be opened: the app's permission covers only files it made or was handed
    /// like this. Gives a new session, not yet kept, and the ids chosen. `account` is the address signed in
    /// with, so that the page starts on that account.
    static func pick(account: String?, page: (@MainActor @Sendable (URL) -> Void)? = nil) async throws -> (session: GoogleSession, picked: [String]) {
        try await authorize(picking: true, account: account, page: page)
    }

    /// Keeps this session's sign-in on the device, in place of any before it.
    func keep() {
        Keychain.save(refreshToken)
    }

    private static func authorize(picking: Bool, account: String?, page: (@MainActor @Sendable (URL) -> Void)?) async throws -> (session: GoogleSession, picked: [String]) {
        guard let client = GoogleClient.load() else { throw SignInError.noClient }
        // An iOS client's redirect is its id turned round, as a URL scheme.
        let scheme = client.id.split(separator: ".").reversed().joined(separator: ".")
        var redirectURI = "\(scheme):/oauth2redirect"
        #if os(macOS)
        // A Desktop client has a secret and is answered on a loopback port.
        let receiver = client.secret == nil ? nil : try LoopbackReceiver()
        defer { receiver?.stop() }
        if let receiver { redirectURI = "http://127.0.0.1:\(try await receiver.start())" }
        #endif

        let verifier = random()
        let challenge = base64URL(Data(SHA256.hash(data: Data(verifier.utf8))))
        let state = random()
        var url = URLComponents(string: client.authEndpoint)!
        url.queryItems = [
            URLQueryItem(name: "client_id", value: client.id),
            URLQueryItem(name: "redirect_uri", value: redirectURI),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "scope", value: GoogleClient.scope),
            URLQueryItem(name: "code_challenge", value: challenge),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "access_type", value: "offline"),
            // Signing in, Google first asks which account: the browser may be signed in to several, or to the wrong one.
            URLQueryItem(name: "prompt", value: picking ? "consent" : "select_account consent"),
        ]
        if picking {
            // Google's own names for the picker that follows the consent page, limited to spreadsheets, one of them.
            url.queryItems?.append(URLQueryItem(name: "trigger_onepick", value: "true"))
            url.queryItems?.append(URLQueryItem(name: "mimetypes", value: "application/vnd.google-apps.spreadsheet"))
            if let account, account.contains("@") { url.queryItems?.append(URLQueryItem(name: "login_hint", value: account)) }
        }
        let signInPage = url.url!
        let answer: [String: String]
        #if os(macOS)
        if let receiver {
            await page?(signInPage)
            await MainActor.run { _ = NSWorkspace.shared.open(signInPage) }
            answer = try await receiver.redirect()
        } else {
            let sheet = await SignInSheet()
            answer = try await sheet.redirect(from: signInPage, scheme: scheme)
        }
        #else
        let sheet = await SignInSheet()
        answer = try await sheet.redirect(from: signInPage, scheme: scheme)
        #endif
        if let error = answer["error"] {
            throw error == "access_denied" ? SignInError.cancelled : SignInError.refused(error)
        }
        guard let code = answer["code"], answer["state"] == state else { throw SignInError.refused("unexpected reply") }

        var form = [
            "code": code,
            "client_id": client.id,
            "redirect_uri": redirectURI,
            "grant_type": "authorization_code",
            "code_verifier": verifier,
        ]
        form["client_secret"] = client.secret
        let reply = try await post(client.tokenEndpoint, form)
        // Google lets the user untick the permission and still finish signing in.
        guard (reply["scope"] as? String ?? "").contains(GoogleClient.scope) else { throw SignInError.missingPermission }
        guard let refresh = reply["refresh_token"] as? String, let access = reply["access_token"] as? String else {
            throw SignInError.refused(reply["error_description"] as? String ?? "no token returned")
        }
        let session = GoogleSession(client: client, refreshToken: refresh)
        session.accessTokenValue = access
        session.expires = Date().addingTimeInterval((reply["expires_in"] as? Double ?? 3600) - 60)
        let picked = (answer["picked_file_ids"] ?? "").split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return (session, picked)
    }

    /// Forgets the account on this device. Google is not asked to withdraw the permission: that would withdraw
    /// it for every device signed in with the same account (a household's other Macs and phones), and with it
    /// the spreadsheets other people shared. Withdrawing it altogether is done at myaccount.google.com/permissions.
    func signOut() {
        Keychain.delete()
    }

    /// Drops the access token in hand, so that the next request gets a new one from Google. For when Google
    /// has turned it away before its hour is up.
    func forgetAccessToken() {
        lock.lock()
        accessTokenValue = nil
        expires = .distantPast
        lock.unlock()
    }

    /// The address of the signed-in account, to show in the app. Read with
    /// the same narrow permission; no profile scope is requested.
    func accountEmail() async -> String? {
        guard let token = try? accessToken(),
              let url = URL(string: "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)") else { return nil }
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        guard let (data, _) = try? await URLSession.shared.data(for: request),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let user = json["user"] as? [String: Any] else { return nil }
        return user["emailAddress"] as? String
    }

    // MARK: AccessTokens (called by the core from a background thread)

    func accessToken() throws -> String {
        lock.lock()
        defer { lock.unlock() }
        if let token = accessTokenValue, expires > Date() {
            return token
        }
        var form = ["client_id": client.id, "refresh_token": refreshToken, "grant_type": "refresh_token"]
        form["client_secret"] = client.secret

        let done = DispatchSemaphore(value: 0)
        var outcome: Result<[String: Any], Error> = .failure(URLError(.unknown))
        Task.detached { [endpoint = client.tokenEndpoint] in
            do { outcome = .success(try await Self.post(endpoint, form)) } catch { outcome = .failure(error) }
            done.signal()
        }
        done.wait()

        switch outcome {
        case .failure(let error):
            throw CoffeeCanError.Network(message: error.localizedDescription)
        case .success(let reply):
            guard let token = reply["access_token"] as? String else {
                // The grant was revoked or expired: the user has to sign in again.
                throw CoffeeCanError.Auth(message: reply["error_description"] as? String ?? "Sign in to Google again.")
            }
            accessTokenValue = token
            expires = Date().addingTimeInterval((reply["expires_in"] as? Double ?? 3600) - 60)
            return token
        }
    }

    // MARK: Helpers

    private static func post(_ endpoint: String, _ form: [String: String]) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: endpoint)!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        var body = URLComponents()
        body.queryItems = form.map { URLQueryItem(name: $0.key, value: $0.value) }
        // URLComponents leaves "+" alone, which a form would read as a space.
        request.httpBody = body.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B").data(using: .utf8)
        do {
            let (data, _) = try await URLSession.shared.data(for: request)
            return (try JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
        } catch {
            throw SignInError.network(error.localizedDescription)
        }
    }

    private static func random() -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        return base64URL(Data(bytes))
    }

    private static func base64URL(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }
}

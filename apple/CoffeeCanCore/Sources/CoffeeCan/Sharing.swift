// Sharing the open profile's spreadsheet from the app (Isaac, 2026-12-05).
//
// The spreadsheet is a file in the user's own Google Drive, and sharing it is Google's: the app adds a person
// as a viewer or an editor (core sharing.rs), Google emails them in the user's name, and they open it in their
// own Coffee Can with "Open one shared with you". Only people are added here, never a link for anyone.

import CoffeeCanCore
import SwiftUI

struct SharingSettings: View {
    @EnvironmentObject private var model: AppModel
    /// The open profile's name, for the words.
    let profile: String

    @State private var sharing: Sharing?
    @State private var email = ""
    @State private var role = ShareRole.viewer
    @State private var working = false
    @State private var problem: String?
    @State private var said: String?

    /// What Google's email to the person carries, so that they know where to open it.
    static let note = "I'm sharing my Coffee Can portfolio with you. To open it in the app: get Coffee Can at getcoffeecan.com, sign in with this Google account, and choose \"Open one shared with you\"."

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(sharing?.canShare == false
                 ? "Only somebody who may share \(profile) can change who sees it."
                 : "Share \(profile) with somebody's Google account. They see the whole spreadsheet, every owner's holdings, in their own Coffee Can.")
                .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            if let sharing, !sharing.people.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    Hairline()
                    ForEach(sharing.people, id: \.id) { person in
                        Row {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(Self.title(person)).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                                Text(Self.detail(person)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                            }
                        } controls: {
                            if sharing.canShare, person.role != .owner, !person.me {
                                if person.person {
                                    Button(person.role == .viewer ? "Make editor" : "Make viewer") {
                                        change { try await model.setShareRole(entry: person.id, role: person.role == .viewer ? .editor : .viewer) }
                                    }
                                    .buttonStyle(QuietButtonStyle())
                                }
                                Button("Remove") { change { try await model.unshare(entry: person.id) } }
                                    .buttonStyle(QuietButtonStyle())
                            }
                        }
                        .padding(.vertical, 10)
                        Hairline()
                    }
                }
            }
            if sharing?.canShare == true {
                Row {
                    Field(label: "", text: $email, prompt: "Their Google account's email", onSubmit: invite)
                        .frame(maxWidth: 300)
                    HStack(spacing: 5) {
                        Chip(title: "Viewer", selected: role == .viewer) { role = .viewer }
                        Chip(title: "Editor", selected: role == .editor) { role = .editor }
                    }
                } controls: {
                    Button(working ? "Sharing" : "Share", action: invite)
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(working || email.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
            if let problem {
                Text(problem).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            } else if let said {
                Text(said).font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .task(id: model.spreadsheet?.id) { await read() }
    }

    private static func title(_ person: SharedWith) -> String {
        let name = person.name.isEmpty ? person.email : person.name
        return person.me ? "\(name) (you)" : name
    }

    private static func detail(_ person: SharedWith) -> String {
        let role = switch person.role {
        case .owner: "Owner"
        case .editor: "Editor: can change it"
        case .viewer: "Viewer: can only look"
        }
        return person.email.isEmpty || person.email == person.name ? role : "\(person.email)  ·  \(role)"
    }

    private func read() async {
        sharing = nil
        problem = nil
        said = nil
        do { sharing = try await model.sharing() } catch { problem = plainWords(error) }
    }

    private func invite() {
        let address = email.trimmingCharacters(in: .whitespaces)
        guard !address.isEmpty, !working else { return }
        let as_ = role
        // The sample only shows how it goes: nobody is written to.
        change(then: model.sample ? "Sample data: nobody was emailed. With your own portfolio Google emails \(address), and in Coffee Can they choose \"Open one shared with you\"."
               : "Google has emailed \(address). In Coffee Can they choose \"Open one shared with you\".") {
            let now = try await model.share(email: address, role: as_, note: Self.note)
            await MainActor.run { email = "" }
            return now
        }
    }

    private func change(then words: String? = nil, _ work: @escaping () async throws -> Sharing) {
        working = true
        problem = nil
        said = nil
        Task {
            do {
                sharing = try await work()
                said = words
            } catch {
                problem = plainWords(error)
            }
            working = false
        }
    }
}

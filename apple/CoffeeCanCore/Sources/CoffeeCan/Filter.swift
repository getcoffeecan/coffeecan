// Narrowing a view to some of what it shows: by asset type, theme, account, owner
// or tax treatment. Nothing picked means everything; picking a label shows
// only that one, picking more adds them.

import SwiftUI

/// What a view is narrowed to: for each dimension, the labels picked. A
/// dimension with none picked is not narrowed.
struct Facets: Equatable {
    private(set) var picked: [Dimension: Set<String>] = [:]

    var isEmpty: Bool { picked.values.allSatisfy(\.isEmpty) }

    func picked(_ dimension: Dimension) -> Set<String> { picked[dimension] ?? [] }

    /// Whether something with these labels is shown.
    func shows(_ label: (Dimension) -> String) -> Bool {
        picked.allSatisfy { dimension, labels in labels.isEmpty || labels.contains(label(dimension)) }
    }

    /// Picks a label, or lets go of it.
    mutating func toggle(_ dimension: Dimension, _ label: String) {
        var labels = picked[dimension] ?? []
        if labels.contains(label) { labels.remove(label) } else { labels.insert(label) }
        picked[dimension] = labels
    }

    /// Picks a label or lets go of it, an asset type taking its subtypes with it (Isaac, 2026-12-08): a type
    /// picked picks its subtypes, a type let go of lets go of them, and a subtype let go of leaves its type
    /// picked, so that "Stocks" less one subtype is one click. A type whose last subtype goes, goes too.
    mutating func pick(_ dimension: Dimension, _ label: String, subtypes: [String: [String]]) {
        toggle(dimension, label)
        guard !subtypes.isEmpty else { return }
        var subs = picked(.subtype)
        if dimension == .type {
            let own = Set(subtypes[label] ?? [])
            if picked(.type).contains(label) {
                subs.formUnion(own)
            } else {
                // Not what another picked type has under the same name.
                subs.subtract(own.subtracting(picked(.type).flatMap { subtypes[$0] ?? [] }))
            }
            picked[.subtype] = subs
        } else if dimension == .subtype, !subs.contains(label) {
            picked[.type] = picked(.type).filter { type in
                let own = subtypes[type] ?? []
                return !own.contains(label) || !subs.isDisjoint(with: own)
            }
        }
    }

    /// Whether an asset type is picked with some of its subtypes left out.
    func partly(_ type: String, subtypes: [String: [String]]) -> Bool {
        let subs = picked(.subtype)
        return picked(.type).contains(type) && !subs.isEmpty && !Set(subtypes[type] ?? []).isSubset(of: subs)
    }

    /// Lets go of everything picked of a kind; the asset types take their subtypes with them.
    mutating func clear(_ dimension: Dimension, subtypes: [String: [String]]) {
        if dimension == .type {
            picked[.subtype] = picked(.subtype).subtracting(picked(.type).flatMap { subtypes[$0] ?? [] })
        }
        picked[dimension] = []
    }

    mutating func clear(_ dimension: Dimension) { picked[dimension] = [] }
    mutating func clear() { picked = [:] }

    /// Forgets labels that are no longer there, and a pick of every label,
    /// which narrows nothing.
    mutating func settle(_ labels: [Dimension: [String]]) {
        for (dimension, chosen) in picked {
            let known = Set(labels[dimension] ?? [])
            let kept = chosen.intersection(known)
            picked[dimension] = kept.count == known.count ? [] : kept
        }
    }

    /// Asset types and subtypes picked together, as one choice. A subtype picked narrows its own asset type
    /// where that is picked too ("Stocks" and "US stocks": the US stocks), and adds to the others ("Stocks" and
    /// "T-bills": every stock, and the T-bills). Without this the two would shut each other out. `subtypes` says
    /// which subtypes each asset type has.
    func together(_ subtypes: [String: [String]]) -> Facets {
        let types = picked(.type), subs = picked(.subtype)
        guard !types.isEmpty, !subs.isEmpty else { return self }
        var allowedTypes = types, allowedSubs = subs
        // A subtype's name under a picked type is that type's: it brings in no other type that has the name too.
        let claimed = Set(types.flatMap { subtypes[$0] ?? [] })
        for (type, own) in subtypes {
            if types.contains(type) {
                if subs.isDisjoint(with: own) { allowedSubs.formUnion(own) }
            } else if !subs.subtracting(claimed).isDisjoint(with: own) {
                allowedTypes.insert(type)
            }
        }
        var out = self
        out.picked[.type] = allowedTypes
        out.picked[.subtype] = allowedSubs
        return out
    }

    /// The labels left out, for a calculation that is told what to hide.
    func hidden(among labels: [Dimension: [String]]) -> [Dimension: Set<String>] {
        var out: [Dimension: Set<String>] = [:]
        for (dimension, chosen) in picked where !chosen.isEmpty {
            out[dimension] = Set(labels[dimension] ?? []).subtracting(chosen)
        }
        return out
    }
}

/// The filter of a view: one quiet line saying what it is narrowed to, which
/// opens to a row of labels for each dimension.
struct FacetFilter<Trailing: View>: View {
    /// The labels of each dimension, in the order to show them.
    let labels: [Dimension: [String]]
    @Binding var facets: Facets
    @Binding var open: Bool
    /// What can be narrowed by, in order.
    var among: [Dimension] = Dimension.filters
    /// The subtypes each asset type has. Every subtype is offered whatever asset types are picked (Isaac,
    /// 2026-12-08: a subtype of another type is to be picked beside a type); kept for the callers' sake.
    var subtypes: [String: [String]] = [:]
    /// Other controls that share the line.
    @ViewBuilder var trailing: Trailing

    /// The labels to pick from: all of them, whatever else is picked.
    private func offered(_ facets: Facets) -> [Dimension: [String]] { labels }

    /// Only a dimension with more than one label is worth narrowing.
    private var dimensions: [Dimension] {
        let offered = offered(facets)
        return among.filter { (offered[$0]?.count ?? 0) > 1 || !facets.picked($0).isEmpty }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Flow(spacing: 6) {
                Button { open.toggle() } label: {
                    HStack(spacing: 5) {
                        Text(facets.isEmpty ? "Filter" : "Filtered")
                        Image(systemName: "chevron.down").font(.ui(size: 8, weight: .bold))
                            .rotationEffect(.degrees(open ? 180 : 0))
                    }
                }
                .buttonStyle(QuietButtonStyle(tint: facets.isEmpty ? Ink.muted : Ink.text))
                // What it is narrowed to stays in sight when the rows are closed.
                ForEach(dimensions.filter { !facets.picked($0).isEmpty }) { dimension in
                    Token(text: "\(dimension.title): \(facets.picked(dimension).sorted().joined(separator: ", "))") {
                        facets.clear(dimension, subtypes: subtypes)
                    }
                }
                if !facets.isEmpty {
                    Button("Show everything") { facets.clear() }.buttonStyle(QuietButtonStyle())
                }
                trailing
            }
            .padding(.leading, -10)
            if open {
                VStack(alignment: .leading, spacing: Device.phone ? 14 : 10) {
                    ForEach(dimensions) { dimension in
                        let chips = Flow(spacing: 5) {
                            // Filled while the dimension is not narrowed.
                            Chip(title: "All", selected: facets.picked(dimension).isEmpty) { facets.clear(dimension, subtypes: subtypes) }
                            ForEach(offered(facets)[dimension] ?? [], id: \.self) { label in
                                Chip(title: label, selected: facets.picked(dimension).contains(label),
                                     partial: dimension == .type && facets.partly(label, subtypes: subtypes)) {
                                    var now = facets
                                    now.pick(dimension, label, subtypes: subtypes)
                                    now.settle(offered(now))
                                    facets = now
                                }
                            }
                        }
                        if Device.phone {
                            VStack(alignment: .leading, spacing: 7) {
                                Eyebrow(dimension.title)
                                chips
                            }
                        } else {
                            HStack(alignment: .firstTextBaseline, spacing: 12) {
                                Text(dimension.title).font(.body13).foregroundStyle(Ink.faint)
                                    .frame(width: 96, alignment: .leading)
                                chips
                            }
                        }
                    }
                }
            }
        }
        .animation(.snappy(duration: 0.15), value: open)
        .onChange(of: labels) { facets.settle(offered(facets)) }
    }
}

extension FacetFilter where Trailing == EmptyView {
    init(labels: [Dimension: [String]], facets: Binding<Facets>, open: Binding<Bool>, among: [Dimension] = Dimension.filters,
         subtypes: [String: [String]] = [:]) {
        self.init(labels: labels, facets: facets, open: open, among: among, subtypes: subtypes) { EmptyView() }
    }
}

/// One thing a view is narrowed to, with a cross to let go of it.
private struct Token: View {
    let text: String
    let remove: () -> Void

    var body: some View {
        Button(action: remove) {
            HStack(spacing: 6) {
                Text(text).lineLimit(1)
                Image(systemName: "xmark").font(.ui(size: 8, weight: .bold))
            }
            .font(.ui(size: 12, weight: .medium))
            .foregroundStyle(Ink.text)
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(Capsule().fill(Ink.surface))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help("Stop narrowing by this")
    }
}

extension Atom {
    /// The labels each filter dimension has among these, sorted.
    static func labels(of atoms: [Atom]) -> [Dimension: [String]] {
        var out: [Dimension: [String]] = [:]
        for dimension in Dimension.filters {
            out[dimension] = Set(atoms.map { $0.label(dimension) }).sorted()
        }
        return out
    }

    /// The subtypes each asset type has among these.
    static func subtypes(of atoms: [Atom]) -> [String: [String]] {
        Dictionary(grouping: atoms, by: { $0.label(.type) }).mapValues { Set($0.map { $0.label(.subtype) }).sorted() }
    }
}

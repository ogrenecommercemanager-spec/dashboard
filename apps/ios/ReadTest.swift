import Foundation

// Simulator-only driver for the normal merchant screen. Never submit a mutation.
@MainActor
func verifyRead(_ session: CatalogSession) async {
  let env = ProcessInfo.processInfo.environment
  guard let email = env["READ_EMAIL"], email.hasSuffix("@example.invalid"),
    let password = env["READ_PASSWORD"], let run = UUID(uuidString: env["READ_RUN"] ?? "")
  else { return }
  let dir = URL.documentsDirectory.appending(path: run.uuidString)
  func mark(_ name: String) throws {
    try Data().write(to: dir.appending(path: name))
  }
  do {
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    session.email = email
    session.password = password
    try await session.signIn()
    guard let a = session.stores.first(where: { $0.id == env["READ_A"] }),
      a.role == "owner" else { return }
    try await session.open(a)
    if env["READ_EDIT"] == "1" {
      guard session.products.count == 1, let before = session.products.first,
        before.id == env["READ_PRODUCT"], before.name == "Cedar Candle",
        before.currency == "USD", before.unit_price_minor == 1295 else { return }
      try mark("ready")
      for _ in 0..<600 {
        if FileManager.default.fileExists(atPath: dir.appending(path: "refresh").path) {
          try await session.open(a)
          guard let after = session.products.first, after.id == before.id,
            after.name == before.name, after.currency == "USD",
            after.unit_price_minor == 1450, after.version != before.version else { return }
          try mark("passed")
          return
        }
        try await Task.sleep(for: .milliseconds(200))
      }
      return
    }
    guard let b = session.stores.first(where: { $0.id == env["READ_B"] }) else { return }
    guard session.products.count == 1, let row = session.products.first,
      row.id == env["READ_PRODUCT"], row.name == "Cedar Mug",
      row.currency == "USD", row.unit_price_minor == 1295 else { return }
    try mark("ready")
    for _ in 0..<300 {
      if FileManager.default.fileExists(atPath: dir.appending(path: "switch").path) { break }
      try await Task.sleep(for: .milliseconds(200))
    }
    try await session.open(b)
    guard session.products.map(\.name) == ["Birch Bowl"] else { return }
    try mark("switched")
    for _ in 0..<300 {
      if FileManager.default.fileExists(atPath: dir.appending(path: "revoked").path) { break }
      try await Task.sleep(for: .milliseconds(200))
    }
    await session.perform { try await session.open(b) }
    guard session.products.isEmpty, session.store == nil,
      session.message.hasPrefix("Access changed") else { return }
    try mark("passed")
  } catch {
    try? mark("failed")
  }
}

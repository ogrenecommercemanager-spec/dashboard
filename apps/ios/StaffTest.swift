import Foundation

// Separate simulator bundle. Edits only the synthetic catalog-only fixture.
@MainActor
func verifyStaff(_ session: CatalogSession) async {
  let env = ProcessInfo.processInfo.environment
  guard let email = env["STAFF_EMAIL"], email.hasSuffix("@example.invalid"),
    let password = env["STAFF_PASSWORD"], let run = UUID(uuidString: env["STAFF_RUN"] ?? "")
  else { return }
  let dir = URL.documentsDirectory.appending(path: run.uuidString)
  func mark(_ name: String) throws {
    try Data().write(to: dir.appending(path: name))
  }
  func waitFor(_ name: String) async throws {
    for _ in 0..<600 {
      if FileManager.default.fileExists(atPath: dir.appending(path: name).path) { return }
      try await Task.sleep(for: .milliseconds(200))
    }
    throw URLError(.timedOut)
  }
  do {
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    session.email = email
    session.password = password
    try await session.signIn()
    guard let a = session.stores.first(where: { $0.id == env["STAFF_A"] }),
      let b = session.stores.first(where: { $0.id == env["STAFF_B"] }),
      a.role == "catalog_only", b.role == "employee" else { return }
    try await session.open(b)
    guard session.rights.contains("orders.fulfill"), session.products.map(\.name) == ["Birch Bowl"]
    else { return }
    try await session.open(a)
    guard session.rights == ["catalog.edit"], !session.canPrice, session.fulfillment == nil,
      session.products.count == 1, let row = session.products.first,
      row.name == "Cedar Web", row.unit_price_minor == 1295 else { return }
    session.edit(row)
    session.name = "Cedar Mobile"
    try await session.save()
    guard session.product?.name == "Cedar Mobile", session.product?.unit_price_minor == 1295
    else { return }
    session.edit(nil)
    try mark("edited")
    try await waitFor("revoked")
    await session.perform { try await session.open(a) }
    guard session.store == nil, session.products.isEmpty, session.product == nil,
      session.message.hasPrefix("Access changed") else { return }
    try await session.refresh()
    guard session.stores.map(\.id) == [b.id] else { return }
    try mark("passed")
  } catch {
    try? mark("failed")
  }
}

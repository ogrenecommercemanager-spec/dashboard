// Compiled only for the separate simulator test bundle.
import Foundation

private struct Fixture: Decodable {
  struct User: Decodable { let email, password, role: String }
  let users: [User]
  let business, product: UUID
  let expired: String
}
private enum Failure: Error { case mismatch }
private func require(_ ok: Bool) throws { if !ok { throw Failure.mismatch } }

@MainActor func parity(_ session: CatalogSession) async {
  let dir = URL.documentsDirectory
  let input = dir.appending(path: "fixture.json")
  let result = dir.appending(path: "result")
  var stage = "input"
  do {
    let data = try Data(contentsOf: input)
    try FileManager.default.removeItem(at: input)
    let fixture = try JSONDecoder().decode(Fixture.self, from: data)
    func patch(_ token: String, _ changes: ProductChanges) async throws -> Product {
      try await updateProduct(
        baseURL: api, token: token, business: fixture.business, id: fixture.product, input: changes)
    }
    for user in fixture.users {
      stage = user.role + " sign in"
      session.reset()
      session.email = user.email
      session.password = user.password
      try await session.signIn()
      guard
        let business = session.stores.first(where: { UUID(uuidString: $0.id) == fixture.business })
      else { throw Failure.mismatch }
      try require(business.role == user.role)
      try await session.open(business)
      try require(session.canPrice == (user.role == "owner"))
      guard
        let product = session.products.first(where: { UUID(uuidString: $0.id) == fixture.product })
      else { throw Failure.mismatch }
      session.edit(product)
      stage = user.role + " edit"
      session.name = "Cedar candle · " + user.role
      if session.canPrice { session.cents = "1850" }
      try await session.save()
      try require(
        session.product?.name == "Cedar candle · " + user.role
          && session.product?.unit_price_minor == 1850)
      if user.role == "owner" {
        stage = "business switch"
        guard let empty = session.stores.first(where: { $0.id != business.id }) else {
          throw Failure.mismatch
        }
        try await session.open(empty)
        try require(
          session.products.isEmpty && session.product == nil && session.name.isEmpty
            && session.cents.isEmpty)
        try await session.open(business)
        try require(session.products.count == 1)
      }
      if !session.canPrice {
        stage = user.role + " price"
        do {
          _ = try await patch(
            session.token, ProductChanges(expected_version: nil, name: nil, slug: nil, unit_price_minor: 1))
          throw Failure.mismatch
        } catch let e as APIError { try require(e.code == "FORBIDDEN") }
      }
    }
    stage = "revocation"
    try require(session.store?.role == "employee")
    try "ready".write(to: result, atomically: true, encoding: .utf8)
    for _ in 0..<300 {
      if FileManager.default.fileExists(atPath: dir.appending(path: "revoked").path) { break }
      try await Task.sleep(for: .milliseconds(100))
    }
    session.name = "Denied"
    await session.perform(session.save)
    try require(
      session.store == nil && session.products.isEmpty && session.product == nil
        && !session.reference.isEmpty && session.message.hasPrefix("Access changed"))
    for (token, code) in [(session.token, "FORBIDDEN"), (fixture.expired, "UNAUTHORIZED")] {
      stage = code + " price"
      do {
        _ = try await patch(token, ProductChanges(expected_version: nil, name: nil, slug: nil, unit_price_minor: 1))
        throw Failure.mismatch
      } catch let e as APIError { try require(e.code == code) }
    }
    stage = "expiry"
    session.token = fixture.expired
    await session.perform {
      _ = try await patch(
        session.token, ProductChanges(expected_version: nil, name: "Expired", slug: nil, unit_price_minor: nil))
    }
    try require(session.token.isEmpty && session.message.hasPrefix("Session expired"))
    try "passed".write(to: result, atomically: true, encoding: .utf8)
  } catch {
    try? ("failed " + stage + " " + ((error as? APIError)?.code ?? "")).write(
      to: result, atomically: true, encoding: .utf8)
  }
}

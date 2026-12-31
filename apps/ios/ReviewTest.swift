import Foundation

// Local emulator fixture only. Use the same session calls as the merchant buttons.
@MainActor
func verifyReview(_ session: CatalogSession) async {
  let env = ProcessInfo.processInfo.environment
  guard let email = env["REVIEW_EMAIL"], email.hasSuffix("@example.invalid"),
    let password = env["REVIEW_PASSWORD"], let run = UUID(uuidString: env["REVIEW_RUN"] ?? "")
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
    guard let store = session.stores.first(where: { $0.id == env["REVIEW_STORE"] }) else { return }
    try await session.open(store)
    try await session.loadReviews()
    guard let web = session.reviews?.first, web.status == "simulated",
      web.revision == env["REVIEW_WEB"], web.policy == "description-preview-v1" else { return }
    try mark("web")
    try await waitFor("draft")
    try await session.loadReviews()
    guard let next = session.reviews?.first, next.status == "awaiting_approval",
      next.revision != web.revision, next.policy == web.policy, next.previous_copy == web.proposed_copy,
      next.proposed_copy == "Hand-poured in small batches." else { return }
    try mark("preview")
    try await waitFor("approve")
    try await session.decide(next, "approved")
    guard let receipt = session.reviews?.first, receipt.status == "simulated",
      receipt.revision == next.revision, receipt.request_id != nil, receipt.reviewer == web.reviewer
    else { return }
    session.closeStore()
    guard session.reviews == nil else { return }
    try mark("done")
  } catch { try? mark("failed") }
}

// Compiled only into the disposable simulator test bundle.
import Foundation

private struct PilotFixture: Decodable {
  let email, password, stage, business: String
}
private enum Mismatch: Error { case unexpected }
@MainActor func onboardingParity(_ session: CatalogSession) async {
  let dir = URL.documentsDirectory
  let input = dir.appending(path: "onboarding.json")
  let result = dir.appending(path: "onboarding-result")
  var check = "fixture"
  do {
    let data = try Data(contentsOf: input)
    try FileManager.default.removeItem(at: input)
    let fixture = try JSONDecoder().decode(PilotFixture.self, from: data)
    check = "sign-in"
    session.email = fixture.email
    session.password = fixture.password
    try await session.signIn()
    guard let id = UUID(uuidString: fixture.business) else { throw Mismatch.unexpected }
    if fixture.stage == "foreign" {
      check = "foreign read"
      guard !session.stores.contains(where: { $0.id == fixture.business }) else { throw Mismatch.unexpected }
      do {
        _ = try await getOnboarding(baseURL: api, token: session.token, business: id)
        throw Mismatch.unexpected
      } catch let error as APIError where error.code == "FORBIDDEN" {}
    } else {
      check = "store"
      guard let business = session.stores.first(where: { $0.id == fixture.business }) else { throw Mismatch.unexpected }
      try await session.open(business)
      check = "progress"
      guard let progress = session.setup, progress.business_id == fixture.business,
            progress.timezone == "America/Chicago", progress.current_step == fixture.stage,
            session.draft?.used == 1 else { throw Mismatch.unexpected }
      if fixture.stage == "catalog" {
        guard progress.version == 2, session.draft?.status == "draft", session.products.isEmpty else { throw Mismatch.unexpected }
      } else {
        check = "receipt and blocker"
        guard progress.version == 6, session.draft?.status == "published",
              session.products.count == 1, session.products.first?.name == "Cedar Coast",
              session.launch?.rehearsal_payment != nil, session.launch?.stripe == false,
              session.launch?.ready == false else { throw Mismatch.unexpected }
      }
      check = "stale write"
      do {
        _ = try await completeOnboardingStep(baseURL: api, token: session.token, business: id,
          step: "profile", input: OnboardingProfile(version: 1, timezone: "UTC", reference: "stale"))
        throw Mismatch.unexpected
      } catch let error as APIError where error.code == "IDEMPOTENCY_CONFLICT" {}
    }
    try "passed".write(to: result, atomically: true, encoding: .utf8)
  } catch {
    try? "failed at \(check)".write(to: result, atomically: true, encoding: .utf8)
  }
}

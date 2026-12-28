// Test-only entry point for a disposable SQLx server on the simulator host.
import Foundation

@main struct FulfillmentParity {
  @MainActor static func main() async throws {
    let args = CommandLine.arguments
    guard args.count == 4, let url = URL(string: args[1]), url.host == "127.0.0.1" else {
      throw URLError(.badURL)
    }
    let session = CatalogSession()
    session.token = "fixture-a"
    session.store = Business(id: "10000000-0000-4000-8000-000000000001", name: "Store A", role: "owner")
    session.orderID = args[2]
    try await session.fulfill(baseURL: url)
    precondition(session.fulfillment?.status == "shipped")
    precondition(session.fulfillment?.tracking == "DEMO-1042")
    precondition(session.fulfillment?.quantity == 2)
    session.orderID = args[3]
    try await session.fulfill(baseURL: url)
    precondition(session.fulfillment?.status == "ready_for_pickup")
    try await session.fulfill("picked_up", baseURL: url)
    precondition(session.fulfillment?.status == "picked_up")
    session.closeStore()
    precondition(session.fulfillment == nil && session.orderID.isEmpty)
    print("Swift verified shipment tracking and completed pickup")
  }
}

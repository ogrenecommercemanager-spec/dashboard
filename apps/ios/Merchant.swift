import SwiftUI
import UserNotifications

#if ONBOARDING_TEST
let api = URL(string: "http://127.0.0.1:18074")!
#else
let api = URL(string: "http://127.0.0.1:18031")!
#endif
extension Business {
  var accessLabel: String { role == "catalog_only" ? "Catalog only" : role.capitalized }
}

private struct Login: Decodable { let idToken: String }
private enum LoginFailure: Error { case rejected }

@MainActor @Observable
final class CatalogSession {
  var email = ""
  var password = ""
  var message = ""
  var reference = ""
  var token = ""
  var stores: [Business] = []
  var store: Business?
  var setup: OnboardingState?
  var draft: CatalogDraft?
  var launch: LaunchState?
  var reviews: [AgentReview]?
  var products: [Product] = []
  var product: Product?
  var name = ""
  var cents = ""
  var notifyOrders = false
  var notifyFulfillment = false
  var notifyManagement = false
  let pairing: String = {
    let key = "localPushPairing"
    if let id = UserDefaults.standard.string(forKey: key) { return id }
    let id = UUID().uuidString
    UserDefaults.standard.set(id, forKey: key)
    return id
  }()
  var orderID = ""
  var tracking = ""
  var fulfillment: Fulfillment?
  var busy = false
  var rights: [String] { staffPolicyV1[store?.role ?? ""] ?? [] }
  var canPrice: Bool { rights.contains("catalog.price") }
  var valid: Bool {
    !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
      && (cents.isEmpty || Int32(cents) != nil)
  }
  func reset() {
    token = ""
    password = ""
    stores = []
    closeStore()
    message = ""
    reference = ""
  }
  func closeStore() {
    reviews = nil
    notifyOrders = false
    notifyFulfillment = false
    notifyManagement = false
    orderID = ""
    tracking = ""
    fulfillment = nil
    setup = nil
    draft = nil
    launch = nil
    store = nil
    products = []
    edit(nil)
  }
  func edit(_ item: Product?) {
    product = item
    name = item?.name ?? ""
    cents = item?.unit_price_minor.map(String.init) ?? ""
    message = ""
    reference = ""
  }
  func perform(_ operation: () async throws -> Void) async {
    guard !busy else { return }
    busy = true
    message = ""
    reference = ""
    defer { busy = false }
    do { try await operation() } catch let error as APIError {
      switch error.code {
      case "UNAUTHORIZED":
        reset()
        message = "Session expired. Sign in again."
      case "REVIEW_CHANGED", "GRANT_EXHAUSTED":
        reviews = nil
        message = "Review unavailable or changed. Reload agent reviews."
      case "PRODUCT_CONFLICT":
        edit(nil)
        message = "Product changed. Refresh the catalog before editing again."
      case "FORBIDDEN":
        closeStore()
        stores = []
        message = "Access changed. Refresh your businesses."
      default: message = error.message
      }
      reference = error.request_id
    } catch is LoginFailure { message = "Check your local email and password." } catch {
      message =
        "Could not reach the local service. Check your connection and refresh before retrying."
    }
  }
  func signIn() async throws {
    var req = URLRequest(
      url: URL(
        string:
          "http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key=demo-only"
      )!)
    req.httpMethod = "POST"
    req.setValue("application/json", forHTTPHeaderField: "Content-Type")
    req.httpBody = try JSONSerialization.data(withJSONObject: [
      "email": email.trimmingCharacters(in: .whitespacesAndNewlines), "password": password,
      "returnSecureToken": true,
    ])
    password = ""
    let (data, response) = try await URLSession.shared.data(for: req)
    guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw LoginFailure.rejected }
    token = try JSONDecoder().decode(Login.self, from: data).idToken
    try await refresh()
  }
  func refresh() async throws {
    closeStore()
    stores = []
    stores = try await listBusinesses(baseURL: api, token: token)
  }
  func open(_ business: Business) async throws {
    closeStore()
    guard let id = UUID(uuidString: business.id) else { throw URLError(.cannotParseResponse) }
    products = try await listProducts(baseURL: api, token: token, business: id)
    store = business
    if business.role == "owner" {
      do {
        let progress = try await getOnboarding(baseURL: api, token: token, business: id)
        setup = progress
        if progress.current_step != "profile" {
          draft = try await latestDraft(baseURL: api, token: token, business: id)
        }
        if ["launch", "pilot", "rehearsed"].contains(progress.current_step) {
          launch = try await checkLaunch(baseURL: api, token: token, business: id,
            input: LaunchInput(action: "inspect", legal: false, contact: "", tax: false, shipping: 0))
        }
      } catch let e as APIError where e.code == "NOT_FOUND" || e.code == "FORBIDDEN" {
        // Older stores and unverified demo accounts may have catalog access only.
      }
    }
  }
  func loadReviews() async throws {
    guard rights.contains("agents.manage"), let store, let business = UUID(uuidString: store.id)
    else { return }
    reviews = nil
    let rows = try await listAgentReviews(baseURL: api, token: token, business: business)
    if self.store?.id == store.id { reviews = rows }
  }
  func decide(_ row: AgentReview, _ decision: String) async throws {
    guard rights.contains("agents.manage"), let store, let business = UUID(uuidString: store.id),
      reviews?.contains(where: { $0.revision == row.revision }) == true else { return }
    let input = ReviewDecision(product_id: row.product_id, product_version: row.product_version,
      revision: row.revision, policy: row.policy, decision: decision)
    reviews = nil
    _ = try await decideAgentReview(baseURL: api, token: token, business: business, input: input)
    if self.store?.id == store.id { try await loadReviews() }
  }
  func saveAlerts() async throws {
    guard let store, let business = UUID(uuidString: store.id) else { return }
    let input = PushPreferences(device: pairing, orders: notifyOrders,
      fulfillment: notifyFulfillment, management: notifyManagement && rights.contains("inventory.adjust"))
    if input.orders || input.fulfillment || input.management {
      guard try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
      else { message = "Allow notifications in Settings to enable alerts."; return }
    }
    _ = try await savePushPreferences(baseURL: api, token: token, business: business, input: input)
    message = "Alert settings saved."
  }
  func fulfill(_ action: String? = nil, baseURL: URL = api) async throws {
    guard rights.contains("orders.fulfill"), let store, let business = UUID(uuidString: store.id),
      let id = UUID(uuidString: orderID.trimmingCharacters(in: .whitespacesAndNewlines))
    else { message = "Check the order ID and business."; return }
    let previous = fulfillment
    fulfillment = nil
    if let action {
      guard let previous, UUID(uuidString: previous.order_id) == id else { return }
      let number = action == "shipped" ? tracking.trimmingCharacters(in: .whitespacesAndNewlines) : ""
      let input = FulfillmentChange(status: action, tracking: number, quantity: previous.quantity)
      do {
        fulfillment = try await recordFulfillment(
          baseURL: baseURL, token: token, business: business, id: id, input: input)
      } catch let error as APIError {
        throw error
      } catch {
        message = "Update unconfirmed. Load the order to check its status before retrying."
        return
      }
    } else {
      fulfillment = try await getFulfillment(baseURL: baseURL, token: token, business: business, id: id)
    }
    tracking = ""
  }
  func save() async throws {
    guard valid, rights.contains("catalog.edit"), let store, let product,
      let business = UUID(uuidString: store.id), let id = UUID(uuidString: product.id)
    else { return }
    let price = Int32(cents)
    let input = ProductChanges(
      expected_version: product.version,
      name: name.trimmingCharacters(in: .whitespacesAndNewlines), slug: nil,
      unit_price_minor: canPrice && price != product.unit_price_minor ? price : nil)
    let result = try await updateProduct(
      baseURL: api, token: token, business: business, id: id, input: input)
    products = products.map { $0.id == result.id ? result : $0 }
    edit(result)
    message = "Product updated."
  }
}

#if !FULFILLMENT_TEST
@main struct Merchant: App {
  @State private var session = CatalogSession()
  var body: some Scene {
    WindowGroup {
      CatalogScreen(session: session)
        #if ONBOARDING_TEST
          .task { await onboardingParity(session) }
        #elseif REVIEW_TEST
          .task { await verifyReview(session) }
        #elseif STAFF_TEST
          .task { await verifyStaff(session) }
        #elseif READ_TEST
          .task { await verifyRead(session) }
        #elseif PARITY
          .task { await parity(session) }
        #endif
    }
  }
}
#endif
struct CatalogScreen: View {
  @State private var handoff: String?
  @Environment(\.colorScheme) private var scheme
  @Bindable var session: CatalogSession
  func submit(_ label: String, _ action: @escaping () async throws -> Void) -> some View {
    Button(label) { Task { await session.perform(action) } }.buttonStyle(.borderedProminent)
  }
  var body: some View {
    NavigationStack {
      Form {
        if session.token.isEmpty {
          Section("Local dashboard account") {
            TextField("Email", text: $session.email).keyboardType(.emailAddress)
              .textInputAutocapitalization(.never).autocorrectionDisabled()
            SecureField("Password", text: $session.password)
            submit("Sign in", session.signIn).disabled(
              session.email.isEmpty || session.password.isEmpty)
          }
          Text("Use a test account created on this Mac.").foregroundStyle(.secondary)
        } else if let store = session.store {
          Section {
            Label(store.name, systemImage: "storefront").font(.headline)
            LabeledContent("Access", value: store.accessLabel)
            Button("Switch business") { session.closeStore() }
          }
          if let setup = session.setup {
            Section("Store setup") {
              LabeledContent("Step", value: setup.current_step.capitalized)
              if let zone = setup.timezone { LabeledContent("Time zone", value: zone) }
              if let error = setup.last_error { Text(error) }
              if let draft = session.draft { LabeledContent("Listing", value: draft.status.capitalized) }
              if let check = session.launch {
                if !check.stripe { Text("Stripe needs attention") }
                if !check.tls { Text("Check the domain certificate") }
                if !check.ready { Text("Review launch requirements on the dashboard") }
                if check.rehearsal_payment != nil { Text("Simulated payment recorded") }
              }
            }
          }
          if session.rights.contains("agents.manage"), let rows = session.reviews {
            ReviewList(session: session, rows: rows)
          } else if let product = session.product {
            Section("Product details") {
              LabeledContent("Name") {
                TextField("Product name", text: $session.name).multilineTextAlignment(.trailing)
              }
              if session.canPrice {
                HStack {
                  Text("Price (USD)")
                  TextField(
                    "0.00",
                    text: Binding(
                      get: {
                        session.cents.isEmpty
                          ? "" : String(format: "%.2f", (Double(session.cents) ?? 0) / 100)
                      },
                      set: { value in
                        let digits = value.filter { $0.isASCII && $0.isNumber }
                        if digits.isEmpty {
                          session.cents = ""
                        } else if let n = Int32(digits) {
                          session.cents = String(n)
                        }
                      })
                  ).keyboardType(.numberPad).monospacedDigit()
                }
              } else if let price = product.unit_price_minor {
                LabeledContent("Price", value: String(format: "$%.2f", Double(price) / 100))
              }
              submit("Save changes", session.save).disabled(
                !session.valid || !session.rights.contains("catalog.edit")
                  || (product.unit_price_minor != nil && session.cents.isEmpty))
              Button("Back to products") { session.edit(nil) }
            }
          } else {
            Section("Products") {
              if session.products.isEmpty { Text("Create your first product on the dashboard.") }
              ForEach(session.products, id: \.id) { item in
                Button {
                  session.edit(item)
                } label: {
                  HStack {
                    Text(item.name)
                    Spacer()
                    if let amount = item.unit_price_minor, let currency = item.currency {
                      Text(currency + String(format: " %.2f", Double(amount) / 100))
                        .foregroundStyle(.secondary)
                    } else {
                      Text("No price").foregroundStyle(.secondary)
                    }
                    Image(systemName: "chevron.right")
                  }
                }
              }
              submit("Refresh catalog") { try await session.open(store) }
            }
            if session.rights.contains("agents.manage") {
              submit("Agent reviews", session.loadReviews)
            }
            if session.rights.contains("orders.fulfill") {
              Section("Order alerts") {
                DisclosureGroup("Choose alerts for this simulator") {
                  Text("Local pairing ID").font(.caption)
                  Text(session.pairing).font(.caption.monospaced()).textSelection(.enabled)
                  Toggle("New orders", isOn: $session.notifyOrders)
                  Toggle("Fulfillment updates", isOn: $session.notifyFulfillment)
                  if session.rights.contains("inventory.adjust") {
                    Toggle("Refunds and low stock", isOn: $session.notifyManagement)
                  }
                  Text("Saving replaces all choices. Turn everything off and save before sharing this device.").font(.caption)
                  submit("Save alerts", session.saveAlerts)
                }
              }
              Section("Order fulfillment") {
                TextField("Order ID", text: $session.orderID)
                  .textInputAutocapitalization(.never).autocorrectionDisabled()
                  .onChange(of: session.orderID) {
                    session.fulfillment = nil
                    session.tracking = ""
                    handoff = nil
                  }
                submit("Load order") { try await session.fulfill() }
                if let item = session.fulfillment {
                  Text("\(item.product) × \(item.quantity)").font(.headline)
                  Text(item.status.replacingOccurrences(of: "_", with: " ").capitalized)
                  if !item.tracking.isEmpty { LabeledContent("Tracking", value: item.tracking) }
                  if item.status == "pending" {
                    TextField("Tracking number", text: $session.tracking).autocorrectionDisabled()
                    Button("Mark shipped") { handoff = "shipped" }
                      .disabled(session.tracking.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    Button("Mark ready for pickup") { handoff = "ready_for_pickup" }
                      .disabled(!session.tracking.isEmpty)
                  } else if item.status == "ready_for_pickup" {
                    Button("Confirm pickup") { handoff = "picked_up" }
                  }
                }
              }.confirmationDialog("Confirm order update", isPresented: Binding(
                get: { handoff != nil }, set: { if !$0 { handoff = nil } }
              ), titleVisibility: .visible) {
                if let action = handoff {
                  Button(action.replacingOccurrences(of: "_", with: " ").capitalized) {
                    Task { await session.perform { try await session.fulfill(action) } }
                  }
                }
              }
            }
          }
        } else {
          Section("Choose a business") {
            if session.stores.isEmpty && session.message.isEmpty {
              Text("Create or join a business on the dashboard.")
            }
            ForEach(session.stores, id: \.id) { business in
              submit(business.name + " · " + business.accessLabel) {
                try await session.open(business)
              }
            }
            submit("Refresh businesses", session.refresh)
          }
        }
        if session.busy { ProgressView() }
        if !session.message.isEmpty {
          Section {
            Label(
              session.message,
              systemImage: session.message == "Product updated."
                ? "checkmark.circle.fill" : "info.circle")
            if !session.reference.isEmpty {
              Text("Request " + session.reference).font(.caption).textSelection(.enabled)
            }
          }
        }
      }
      .scrollDismissesKeyboard(.immediately)
      .navigationTitle(
        session.token.isEmpty
          ? "OEM Catalog"
          : session.store == nil
            ? "Businesses" : session.reviews != nil ? "Agent reviews" : session.product == nil ? "Catalog" : "Edit product"
      )
      .toolbar {
        if !session.token.isEmpty {
          Button("Sign out") {
            session.reset()
            session.email = ""
          }
        }
      }
      .disabled(session.busy)
    }.tint(scheme == .dark ? .mint : Color(red: 0.01, green: 0.38, blue: 0.36))
  }
}

private struct ReviewList: View {
  @Bindable var session: CatalogSession
  let rows: [AgentReview]
  private let labels = [
    "awaiting_approval": "Awaiting approval", "simulated": "Approved · Simulation complete",
    "rejected": "Rejected", "blocked": "Approval unavailable",
    "budget_exhausted": "Preview limit reached for this grant",
  ]

  var body: some View {
    Section {
      Button("Refresh reviews") { Task { await session.perform(session.loadReviews) } }
      Button("Back to catalog") { session.reviews = nil }
      if rows.isEmpty { Text("No description drafts yet.") }
    }
    ForEach(rows, id: \.revision) { row in
      Section(row.product_name) {
        Text("Description agent · Low risk").font(.subheadline)
        Text("Previous simulation").font(.caption)
        Text(row.previous_copy.isEmpty ? "No description yet" : row.previous_copy)
        Text("Proposed description").font(.caption)
        Text(row.proposed_copy)
        Text(labels[row.status] ?? "Unavailable").font(.headline)
        if let reviewer = row.reviewer, let request = row.request_id {
          Text("Reviewer " + reviewer + " · Request " + request).font(.caption)
        } else {
          Text("One simulation per grant. Nothing will go live.").font(.caption)
          Button("Approve simulation") {
            Task { await session.perform { try await session.decide(row, "approved") } }
          }.disabled(row.status != "awaiting_approval" || row.policy != "description-preview-v1")
          Button("Reject draft", role: .destructive) {
            Task { await session.perform { try await session.decide(row, "rejected") } }
          }
        }
        Text("Revision " + row.revision + " · " + row.policy).font(.caption)
      }
    }
  }
}

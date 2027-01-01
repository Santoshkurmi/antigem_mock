# 10 · Protocol adapters and interoperability

[Roadmap](../ROADMAP.md) · [Design and cases](../docs/service-scenarios.md) · [Common checks](../docs/verification.md#service-regressions) · [Progress](../progress.md)

**Milestone outcome** — Verify independent clients against explicit protocol versions and mixed service projects.

Every phase requires the preceding phase's verified evidence, [operator MCP parity](../docs/service-scenarios.md#ai-and-human-control), the relevant [case matrix](../docs/service-scenarios.md#cases) and cumulative checks. Record target-specific exclusions. Never infer live authorization from a test fixture.

<a id="m57"></a>

## M57 · Socket.IO and Engine.IO

After [M56B](../phases/09-workflows.md#m56b). Test event-driven clients that require more than raw WebSockets.

- [x] **M57.1** Pin compatible client and framing versions. Implement polling, upgrade, heartbeat, namespace connection, auth and packet limits as explicit capabilities.
- [x] **M57.2** Add named events, acknowledgments, binary attachments, rooms, broadcast exclusions, reconnect policy and bounded recovery buffers. Explain default and configured delivery behavior.
- [x] **M57.3** Extend the message editor, client, workflow actions, contracts and trace viewer with native packet and application-event views.
- [x] **M57.T** Use a pinned independent client for polling and upgrade, two namespaces and a binary acknowledgment. Deny cross-room sends, malformed packets and expired recovery. Disconnect during upgrade and before an acknowledgment.
- [x] **M57.E** Record version and transport exclusions. Drain both transports, invalidate session handles and verify standalone WebSocket regressions.

<a id="m57a"></a>

## M57A · TCP and UDP peers

After [M57](../phases/10-protocols.md#m57). Describe custom byte protocols with explicit framing.

- [x] **M57A.1** Add independently enabled loopback listeners with dedicated ports, per-peer access policy, connection budgets, idle expiry and bounded queues. Keep control endpoints inaccessible.
- [x] **M57A.2** Provide delimiter, fixed size, length-prefix and datagram framing, text and binary fields, endian choices and per-peer state. Expose partial reads, half-close, timeout, loss and reordering as profile-specific events.
- [x] **M57A.3** Add client controls, fixture hex views, field assertions, synthetic packet generation and timestamped playback. Bound reassembly, output and response amplification.
- [x] **M57A.T** Use independent raw peers for split and coalesced streams, zero-length input, bad length, cancellation, out-of-order datagrams and two unrelated senders. Verify no cross-peer leakage or unsolicited destination.
- [x] **M57A.E** Publish framing limits and differences between streams and datagrams. Close listeners, release ports and verify all buffers reclaimed.

<a id="m57b"></a>

## M57B · MQTT messaging

After [M57A](../phases/10-protocols.md#m57a). Simulate a local broker with a documented client profile.

- [x] **M57B.1** Pin protocol versions, support connection negotiation, scoped topic permissions, client IDs, subscriptions, wildcards and session expiry. Validate each control packet.
- [x] **M57B.2** Implement retained messages, wills, declared quality-of-service levels, acknowledgments, inflight limits, replay and reconnect. Keep protocol delivery separate from application deduplication.
- [x] **M57B.3** Expose topic trees, publications, simulated devices, timeline actions and assertions in authoring and client interfaces.
- [x] **M57B.T** Run an independent publisher and subscribers. Verify retained state and reconnect, forbidden topics, invalid packets, slow readers, dropped acknowledgments and interrupted sessions for every claimed level.
- [x] **M57B.E** Document the verified broker subset. Purge one tenant and restore its snapshot without disturbing a second subscriber.

<a id="m57c"></a>

## M57C · GraphQL services

After [M57B](../phases/10-protocols.md#m57b). Expose typed data through queries, mutations and subscriptions.

- [x] **M57C.1** Import local schema definitions. Validate variables, arguments, aliases, fragments, directives and operation selection with bounded depth, complexity and resolver work.
- [x] **M57C.2** Map fields to authorized records, calculations and workflows. Support nested relationships, cursor connections, partial results, error paths, null propagation, mutation ordering and a pinned subscription transport.
- [x] **M57C.3** Add a schema explorer, operation editor, variables, client examples, test generation and schema diff. Scope introspection separately.
- [x] **M57C.T** Compare independent queries with S02 and a purchase mutation. Test invalid variables, hidden fields, partial failures, costly recursion, cancelled subscriptions and a lost mutation result.
- [x] **M57C.E** Publish supported language and transport profiles. Restore the prior schema and ensure existing HTTP routes remain independent.

<a id="m57d"></a>

## M57D · Protocol Buffers and gRPC

After [M57C](../phases/10-protocols.md#m57c). Handle binary contracts and streaming RPC lifecycles.

- [ ] **M57D.1** Import reviewed local descriptors and resolve types, field presence, enums, maps, repeated values, oneof and unknowns without executing a project compiler. Bound decoded sizes.
- [ ] **M57D.2** Implement a pinned HTTP/2 profile for unary, client streaming, server streaming and bidirectional operations. Map metadata, trailers, status, deadlines, cancellation and flow control.
- [ ] **M57D.3** Add a descriptor explorer, native client console, timed sequences, typed comparisons and explicit handling for unsupported reflection and compression options.
- [ ] **M57D.T** Run independently generated clients for all four operations. Reject malformed lengths and incompatible descriptors, cancel midstream, fail in trailers and test a slow receiver with overlapping calls.
- [ ] **M57D.E** Record the tested library and feature matrix. Drain streams and disable the adapter without changing HTTP/1.1 fixtures.

<a id="m57e"></a>

## M57E · XML, SOAP and document formats

After [M57D](../phases/10-protocols.md#m57d). Test applications that exchange structured documents.

- [ ] **M57E.1** Define safe text, HTML, CSV, XML and custom MIME profiles with charset boundaries, quoting, repeated fields, namespaces and bounded selectors. Keep content inert and prohibit external entity resolution.
- [ ] **M57E.2** Import a reviewed local WSDL and schema subset. Support envelope versions, operation dispatch, headers, body validation and SOAP faults with explicit unsupported extensions.
- [ ] **M57E.3** Add editable templates, schema-driven examples, structural assertions and round trips that preserve significant whitespace and binary references where declared.
- [ ] **M57E.T** Use independent parsers and a SOAP client. Compare quoted CSV, Unicode, namespace aliases and fault envelopes. Deny remote references, expansion, invalid encodings and truncated input. Cancel a large document.
- [ ] **M57E.E** Publish supported schema and media combinations. Restore prior mappings, discard partial documents and verify form and JSON compatibility.

<a id="m57f"></a>

## M57F · HTTP compatibility profiles

After [M57E](../phases/10-protocols.md#m57e). Cover browser behavior and less common service contracts explicitly.

- [ ] **M57F.1** Extend the method registry to declared extension verbs. Define safe rejection of unsupported tunneling and reflection. Verify CORS, OPTIONS, HEAD, redirects, conditional requests, ranges, cache behavior and multipart responses.
- [ ] **M57F.2** Pin local TLS and protocol profiles, negotiation, cookies, compressed representations, charset handling, HTTP/2 multiplexing and byte limits. Separate protocol testing from operator access.
- [ ] **M57F.3** Provide request and response editors, connection diagnostics, native examples and negative application fixtures for each profile. Show unsupported features before activation.
- [ ] **M57F.T** Use an independent browser and HTTP clients for preflight, redirect refusal, range boundaries, stale validators, compressed limits, simultaneous streams, cancelled transfers and invalid negotiation.
- [ ] **M57F.E** Publish the per-method and protocol matrix. Remove temporary trust material and disable new listeners without affecting legacy clients.

<a id="m58"></a>

## M58 · Mixed-service integration review

After [M57F](../phases/10-protocols.md#m57f). Verify a coherent application with interchangeable protocol adapters.

- [ ] **M58.1** Assemble synthetic shop, chat, media and telemetry projects. Pin service, client, data, permission and schema versions and a compatibility matrix for simultaneous and absent adapters.
- [ ] **M58.2** Run correlated scenarios through Studio, CLI and delegated MCP. Verify the same committed state through REST, GraphQL, an event subscriber and a mock AI response. Exercise cancellation and independent reset.
- [ ] **M58.3** Review attack boundaries, resource sharing, migration, downgrade and observability for each new interface. Repeat prior AI, custom API, realtime, SDK and client regressions.
- [ ] **M58.T** Complete S01–S11 and S14 on the selected local matrix. Include partial outages, unsupported builds, stale clients, stalled observers and restart with pending work. Compare independent client traces and final counts.
- [ ] **M58.E** Record integration verdicts by adapter. Withdraw a failing combination and restore the smallest verified configuration. No release follows from this review.

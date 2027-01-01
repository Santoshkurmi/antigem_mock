# Try a weather station over MQTT

[Weather station](../examples/service-mqtt.json) · [Independent clients](../checks/service_mqtt.py) · [Browser checks](../studio/mqtt.mjs) · [Project setup](services.md)

## Publish a reading

1. Start `antigem-mock ui --services` with the realtime feature. In **API Studio** select **Weather station**, **Use template**, **Review changes**, then **Activate**.
2. Choose **Open MQTT client** and **Start broker**. The service gets its own port on 127.0.0.1. The design alone opens no ports.
3. Select **Example QoS 1** and **Play timeline**. The simulated panel subscribes to `weather/+`, publishes `21 C` to `weather/lab` and checks its delivery through an actual TCP connection. Change only the expected text to test a mismatch.
4. Set `retain` on the publish step. A live subscriber receives the ordinary delivery. To test a retained delivery, play a second timeline with only an expect step and set `retain` on that step. Use **Save snapshot**, purge the tenant and restore it. Switch to **north** to see a separate tree.

**Connect a local device** displays the current tenant, client ID and a private password for 30 seconds. The password works until the tenant is purged or restored, the service key expires or is withdrawn, the listener stops or the project changes. Use temporary synthetic clients only. The broker is local plaintext with no uplink, forwarding, TLS or WebSocket endpoint. Never use a real broker credential.

![Local MQTT broker with a weather topic and an acknowledged delivery](images/network-mqtt.png)

## Connect a second program

Use the login for `viewer` with the independent Python package `paho-mqtt==2.1.0`. Supply the port printed by Studio and type the private password at the prompt.

```python
from getpass import getpass
import paho.mqtt.client as mqtt

client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="viewer",
                     protocol=mqtt.MQTTv311, clean_session=False)
client.username_pw_set("default", getpass("Local viewer password "))
def connected(client, userdata, flags, reason, properties):
    if not reason.is_failure and not flags.session_present:
        client.subscribe("weather/#", qos=1)
client.on_connect = connected
client.on_message = lambda client, userdata, msg: print(msg.topic, msg.payload.decode())
client.connect("127.0.0.1", int(input("Local MQTT port ")), 30, bind_address="127.0.0.1")
client.loop_forever()
```

Run the Studio timeline while the viewer is listening. The `sensor` account can publish under `weather` and the `viewer` account can subscribe. Each device belongs to a tenant. A second login for the same ID in that tenant replaces its current connection. The local panel is reserved for the built-in client.

## Contract

| Capability | Supported profile |
| --- | --- |
| Negotiation | MQTT 3.1.1 only, protocol level 4. Require a configured ID of up to 23 bytes, tenant username and device password. No anonymous or assigned IDs. |
| Access | Each device declares separate publish and subscribe roots. A filter starts with an authorized literal root. Use `+` for a complete segment or `#` as the final segment. No global subscription, system topics or shared groups. |
| Payloads | Synthetic UTF-8 text up to 512 bytes without NUL or recognized credential markers. Up to 128 topic bytes, eight nonempty levels, 32 ASCII letters, numbers, dots, underscores or hyphens per level. Maximum remaining length 2,048 bytes per packet. |
| QoS 0 | Deliver once while connected. No ACK, offline queue or retry. Interrupted delivery can be lost. |
| QoS 1 | PUBACK and eight outstanding messages per subscriber. Resume an unclean session before expiry. An attempted, unacknowledged packet reuses its ID with DUP. An offline first delivery uses a fresh send. Repeated publications can produce repeated effects. Deduplicate business operations separately. |
| Pressure | Sixteen queued live deliveries per connection. If an intended queue cannot admit a publication the sender loses the connection without an ACK. Free capacity and retry consciously. A blocked will records a failure. Writes time out after one second. |
| State | Up to 16 configured devices, 24 simultaneous sockets including handshakes, eight filters per session, 16 retained topics per tenant. A zero-byte retained publication removes that topic. Last wills run after interruption, excluding administrative teardown. |
| Time | Three seconds for CONNECT. Keepalive up to 120 seconds with a 1.5× inactivity limit. Keepalive zero uses a local safety ceiling of 180 seconds. Non-clean sessions expire 1–3,600 seconds after disconnect. History is the latest 48 metadata events per tenant. |
| Exclusions | No QoS 2, MQTT 5, arbitrary binary bodies or durable disk sessions. Malformed packets close the connection. A denied subscription receives a failure code. |

## Automate a case

The owner endpoint is `POST /control/v1/service-mqtt`. Use a private ready file. Examples assume revision 1 with key 1.

```sh
antigem-mock api ready.json POST /control/v1/service-mqtt '{"action":"mqtt_start","service":"weather","expected":1,"key_id":1}'
antigem-mock api ready.json POST /control/v1/service-mqtt '{"action":"mqtt_play","service":"weather","expected":1,"tenant":"default","device":"panel","filter":"weather/+","steps":[{"op":"publish","at_ms":0,"topic":"weather/lab","text":"21 C","qos":1},{"op":"expect","topic":"weather/lab","text":"21 C","qos":1}]}'
antigem-mock api ready.json POST /control/v1/service-mqtt '{"action":"mqtt_status"}'
antigem-mock api ready.json POST /control/v1/service-mqtt '{"action":"mqtt_stop","service":"weather","expected":1}'
```

A timeline has 1–16 steps. Publish offsets are nondecreasing from 0 through 3,000 milliseconds. Expect compares the next delivery, with a 750 ms wait. The total limit is six seconds. A timeout or mismatch can leave prior publications visible. Review the log before replaying.

The project MCP tools use the same actions prefixed with `service_`. Read access exposes status. A delegated writer with state access can play a simulated device. Only the owner can start, stop, read external logins with `mqtt_ticket` or control checkpoints. `mqtt_snapshot`, `mqtt_purge` and `mqtt_restore` take the service, expected revision and tenant. Check status to reconcile a lost reply. A single volatile checkpoint per tenant contains retained values and persistent subscriptions and pending deliveries. Purge clears live data, leaving the saved checkpoint available. Restore disconnects that tenant, resets the offline lifetime and requires fresh credentials. Stop the listener to discard all checkpoints and active state.

To run the independent checks, install [pinned test packages](../checks/protocol-requirements.txt) with `python3 -m pip install --require-hashes --no-deps --only-binary :all: -t target/protocol-clients -r checks/protocol-requirements.txt` before disconnecting. Run `python3 -B checks/service_mqtt.py target/release/antigem-mock` in the isolated test environment.

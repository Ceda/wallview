# Restart and write requests

The agent admits one panel restart, OS install, Previous version switch, radio write or network trial at a time. It reserves the operation before downloading, handing a radio job to its worker or forwarding an upload request on the recovery bridge. A busy request ends immediately. Nothing runs later without another request.

The diagnostic text sensor **Operation refusal** and the nullable top-level `operation_refusal` string on `ui.sock` carry the latest reason. The next accepted request clears it. For OS recovery check **Last update detail** and the RAUC operation. For an interrupted radio flash check **Radio status** and resume with Apply. A successful restart command keeps the reservation until the agent exits. Only the OS change that recorded its pending operation can initiate its planned restart. If a restart fails after a slot change, inspect the slot and installer state before manual recovery.

A fresh agent checks persistent storage, pending OS and radio records, network trial state, the supervisor hold and RAUC on the system bus before admitting work. A bus error leaves writes and restarts blocked until a fresh request can verify the installer. Radio recovery itself can proceed with its flash marker present. Health recovery and the watchdog remain independent.

## Network trial contract

The network owner calls `crate::operation::reserve_network()` before staging any candidate. The call acquires the shared reservation and writes `/data/wallview/network-pending` durably before returning. It records the eight-character boot id, a space and whole seconds of boot uptime at admission. A failure means no trial may start.

Keep the returned reservation through verification and commit or restoration of the previous network. Call `finish_network()` only when that work has ended safely. It removes the marker durably and consumes the reservation. Dropping the reservation without finishing leaves the marker for recovery. A live reservation has no timeout.

After a process restart the marker blocks new work for at most 300 seconds from admission in the same boot. A different boot or expiry retires the marker on the next request. The network owner must restore or verify the candidate within that window and reconcile on startup before starting another trial. The marker contains no network settings. An unreadable or malformed marker requires intervention. From a maintenance SSH session, verify that no trial is running and that the working network is restored, then remove only the stale `network-pending` entry and sync the directory. Retry explicitly. This contract provides the admission hook for the network owner. Existing network setup does not yet stage trials.

## Maintenance and development

Direct shell commands bypass the in-process reservation. Before manual writes, check the operation and pending records, exclude new requests by stopping the agent after it is idle, take the supervisor hold for the write and release it after verification. Restore the agent when the work is complete. Never interrupt a running writer to clear a refusal. Emergency recovery is independent.

MQTT starts only on a Dev image with a configuration file. A restart requires exactly `PRESS` on a fresh delivery. The agent discards deliveries marked retained or duplicate and does not log the payload.

# Provisioning flow

Device provisioning steps are split to provide independently verifyiable 
configuration steps in order to provide better contextual information to the 
user at the right time.

Currently provisioning is divided in the following steps:

- **Storage provisioning**: Selecting the right target storage device. A list of 
  available USB mass-storage devices is shown to the user. The user selects the 
  right storage device for LEAP. Typically there will be only a single drive 
  connected to LEAP, but the provisioning step asks for confirmation to avoid 
  deleting valuable data from the drive.

- **Network provisioning**: Configuring the LEAP node network settings so that
  it can work in the right target network. Network connectivity can be 
  independently verified and saving it requires having storage configured.

- **LEAP/S3 configuration**: The last step during provisioning is providing and 
  verifying access to the remote S3 server. During this step, other LEAP 
  configuration details are also accepted, including the manifest fetch interval
  and the download retry settings.

## Provisioning states

```mermaid
stateDiagram
    state "Storage Provisioning" as sp {
        state "Idle" as idle
        state "In Progress" as inprogress

        [*]-->idle
        idle-->inprogress: Client provides configuration details
        inprogress-->[*]
    }
    state "Network Provisioning" as np
    state "LEAP/S3 Provisioning" as lp

    [*] --> sp
    sp --> np: Storage device is configured
    np --> lp: Networking is checked and configured
    lp --> [*]: S3 Access is checked and configured 
```

## Operation handling

```mermaid
flowchart TD
    Request["POST settings with browser-generated operation ID"]
    Valid{"Request well-formed?"}
    Existing{"ID already recorded?"}
    Same{"Same action and settings?"}
    ReturnExisting["202 Accepted</br>Return existing operation and its current state<br/>Do not execute again"]
    RejectID["409 Conflict<br/>ID reused for a different request"]
    Available{"Provisioning slot available?"}
    RejectBusy["409 Conflict<br/>Include active operation ID"]
    Allowed{"Action allowed at current setup step?"}
    RejectState["Reject request<br/>Explain invalid setup step"]
    Accept["Record operation as accepted<br/>Reserve provisioning slot"]
    Response["Return 202 Accepted<br/>with operation ID and polling URL"]
    Worker["Schedule independent worker"]
    Invalid["400 Bad Request<br/>Reject malformed request"]

    Request --> Valid
    Valid -- No --> Invalid
    Valid -- Yes --> Existing
    Existing -- Yes --> Same
    Same -- Yes --> ReturnExisting
    Same -- No --> RejectID
    Existing -- No --> Available
    Available -- No --> RejectBusy
    Available -- Yes --> Allowed
    Allowed -- No --> RejectState
    Allowed -- Yes --> Accept
    Accept --> Response
    Accept --> Worker
```

```mermaid
stateDiagram-v2
    state "Accepted" as Accepted
    state "Running" as Running
    state "Succeeded" as Succeeded
    state "Failed" as Failed

    [*] --> Accepted: Request accepted and slot reserved
    Accepted --> Running: Worker begins execution
    Accepted --> Failed: Execution cannot start
    Running --> Succeeded: Action completes successfully
    Running --> Failed: Action completes unsuccessfully

    note right of Accepted
        Accepted and running hold
        the provisioning slot.
    end note

    note right of Succeeded
        Terminal states release the slot.
        Results remain available for polling.
    end note
```


```mermaid
sequenceDiagram
    autonumber
    participant client as End device (browser)
    participant server as LEAP provisioning server
    client->>server: POST /provision/operation/create { "op_id": "", "op_details": {} }
    server->>client: 202 - { "op_status": "prepared" }
    client->>server: trigger_op(op_id)
    activate server
    server-->>client: 202 - { "op_status": "in_progress" }
    loop until completed
        client->>server: op_status(op_id)
        server-->>client: 200 - { "op_status": "in_progress" }
    end
    deactivate server
    client->>server: op_status(op_id)
    server->>client: 200 - { "op_status": "complete" }

```

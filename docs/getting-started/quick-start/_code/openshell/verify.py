#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

"""Verify model-call receipts in OpenShell security records and local Phoenix."""

import json
from pathlib import Path
from time import sleep
from urllib.error import URLError
from urllib.request import urlopen
from uuid import UUID


def verify_phoenix(matched: dict) -> None:
    url = "http://127.0.0.1:6006/v1/projects/relay-openshell-quickstart/spans?limit=1000"
    for _ in range(15):
        delivered = set()
        try:
            with urlopen(url, timeout=3) as response:
                spans = json.load(response)["data"]
            for span in spans:
                scope_id = span.get("attributes", {}).get("nemo_relay.uuid")
                for event in span.get("events", []):
                    if event.get("name") == "openshell.request.receipt":
                        attributes = event.get("attributes", {})
                        delivered.add(
                            (
                                scope_id,
                                attributes.get("nemo_relay.mark.data.request_id"),
                                attributes.get("nemo_relay.mark.data.http_status"),
                            )
                        )
            if all(receipts & delivered for receipts in matched.values()):
                return
        except URLError:
            pass
        sleep(1)
    raise ValueError("Phoenix did not return the allowed and denied receipts on their matching model spans")


def verify(directory: Path) -> None:
    (directory / "verified.txt").unlink(missing_ok=True)
    events = [json.loads(line) for line in (directory / "events.jsonl").read_text().splitlines() if line.strip()]
    if not events or any(event.get("atof_version") != "0.1" for event in events):
        raise ValueError("Expected a nonempty ATOF 0.1 event file")
    starts = {
        event["uuid"]
        for event in events
        if event.get("kind") == "scope" and event.get("scope_category") == "start" and event.get("category") == "llm"
    }
    closed = {
        event["uuid"]
        for event in events
        if event.get("kind") == "scope"
        and event.get("scope_category") == "end"
        and event.get("category") == "llm"
        and event["uuid"] in starts
    }
    decisions = []
    for line in (directory / "supervisor.log").read_text().splitlines():
        if "OCSF-JSON " in line:
            record = json.loads(line.split("OCSF-JSON ", 1)[1])
            if record.get("class_uid") == 4002:
                decisions.append(record)
    matched = {"Allowed": set(), "Denied": set()}
    for event in events:
        if event.get("kind") != "mark" or event.get("name") != "openshell.request.receipt":
            continue
        if event.get("parent_uuid") not in closed:
            raise ValueError("A receipt has no matching completed model call")
        receipt = event["data"]
        request_id = receipt["request_id"]
        UUID(request_id)
        status = receipt["http_status"]
        if type(status) is not int:
            raise ValueError("Expected an integer HTTP status")
        action = "Allowed" if 200 <= status < 300 else "Denied" if status == 403 else None
        if action and any(
            record.get("metadata", {}).get("correlation_uid") == request_id and record.get("action") == action
            for record in decisions
        ):
            matched[action].add((event["parent_uuid"], request_id, status))
    if not all(matched.values()):
        raise ValueError(
            "Expected a successful receipt and a 403 receipt joined to OpenShell Allowed and Denied HTTP records"
        )
    verify_phoenix(matched)
    (directory / "verified.txt").write_text("RELAY_OPENSHELL_QUICKSTART_OK\n")
    print("RELAY_OPENSHELL_QUICKSTART_OK")


if __name__ == "__main__":
    verify(Path("logs"))

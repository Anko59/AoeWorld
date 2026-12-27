"""The .pyi stubs must describe exactly what the native module exports."""

import ast
from pathlib import Path

import pytest

import aoeworld
from aoeworld import _native

STUB = Path(aoeworld.__file__).with_name("_native.pyi")
ENUMS = STUB.with_name("_native_enums.pyi")
PRODUCTION_ENUMS = STUB.with_name("_native_production_enums.pyi")


def test_every_stubbed_name_exists_and_every_export_is_stubbed():
    stubbed = {
        node.name: node
        for path in (STUB, ENUMS, PRODUCTION_ENUMS)
        for node in ast.parse(path.read_text()).body
        if isinstance(node, (ast.ClassDef, ast.FunctionDef))
    }
    exported = {name for name in dir(_native) if not name.startswith("_")}
    assert set(stubbed) == exported, (set(stubbed) ^ exported)
    for name, node in stubbed.items():
        if isinstance(node, ast.ClassDef):
            cls = getattr(_native, name)
            for member in node.body:
                if isinstance(member, ast.FunctionDef) and not member.name.startswith("__"):
                    assert hasattr(cls, member.name), f"{name}.{member.name}"
                if isinstance(member, ast.AnnAssign) and name[0].isupper():
                    assert hasattr(cls, member.target.id), f"{name}.{member.target.id}"


def test_package_reexports_the_native_api():
    for name in aoeworld.__all__:
        assert hasattr(aoeworld, name), name
    assert aoeworld.UnitKind.VILLAGER != aoeworld.UnitKind.SCOUT
    assert aoeworld.BuildingKind.TOWN_CENTER == aoeworld.BuildingKind.TOWN_CENTER


def test_seeding_task_is_exported_and_declared_in_the_stub():
    tree = ast.parse(ENUMS.read_text())
    task = next(
        node for node in tree.body
        if isinstance(node, ast.ClassDef) and node.name == "UnitTask"
    )
    declared = {
        node.target.id for node in task.body
        if isinstance(node, ast.AnnAssign)
    }
    exported = {name for name in dir(_native.UnitTask) if name.isupper()}
    assert declared == exported, declared ^ exported
    assert "SEEDING" in declared
    assert aoeworld.UnitTask.SEEDING != aoeworld.UnitTask.BUILDING
    assert aoeworld.UnitTask.SEEDING != aoeworld.UnitTask.FARMING


def test_command_result_stub_contains_every_native_member():
    tree = ast.parse(ENUMS.read_text())
    command_result = next(
        node for node in tree.body
        if isinstance(node, ast.ClassDef) and node.name == "CommandResult"
    )
    declared = {
        node.target.id for node in command_result.body
        if isinstance(node, ast.AnnAssign)
    }
    exported = {
        name for name in dir(_native.CommandResult) if name.isupper()
    }
    assert declared == exported, declared ^ exported


@pytest.mark.parametrize("name", ["UnitKind", "BuildingKind", "Tech"])
def test_production_enum_stubs_include_the_current_roster(name):
    tree = ast.parse((PRODUCTION_ENUMS if name == "UnitKind" else ENUMS).read_text())
    enum = next(node for node in tree.body if isinstance(node, ast.ClassDef) and node.name == name)
    declared = {node.target.id for node in enum.body if isinstance(node, ast.AnnAssign)}
    exported = {value for value in dir(getattr(_native, name)) if value.isupper()}
    assert declared == exported, declared ^ exported
    assert any(member.startswith("IMPORTED") for member in declared)

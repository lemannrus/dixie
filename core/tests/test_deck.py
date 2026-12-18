"""Run with python3 -m unittest discover -s core/tests. Never touches Steam or power."""

import importlib.util
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "deck", Path(__file__).resolve().parents[1] / "src/deck.py"
)
deck = importlib.util.module_from_spec(spec)
spec.loader.exec_module(deck)


class Settings(unittest.TestCase):
    def setUp(self):
        self.state = dict(
            profile="769",
            internal=True,
            rates=[45, 60, 80, 90],
            unified=True,
            min=3,
            max=15,
            brightness=63,
            raw=0.63278,
            fps=90,
            unlimited=False,
            watts=15,
            tdp_on=False,
        )
        self.steam = self.enterContext(patch.object(deck, "steam", return_value=self.state))
        self.run = self.enterContext(patch.object(deck, "run"))

    def test_power_and_disconnect_use_fixed_commands(self):
        for cmd, method in [
            ("confirmed_shutdown", "ShutdownPC"),
            ("confirmed_reboot", "RestartPC"),
            ("sleep", "SuspendPC"),
        ]:
            deck.dispatch({"action": cmd})
            self.steam.assert_called_with(
                "(()=>{SteamClient.System." + method + "();return true})()"
            )
        self.run.return_value = "disabled"
        self.assertFalse(deck.dispatch({"action": "confirmed_wifi_off"})["wifi_enabled"])
        self.run.assert_any_call("nmcli", "radio", "wifi", "off")

    def test_raw_dangerous_actions_rejected(self):
        for action in ["shutdown", "reboot", "wifi_off", "confirm", "shell"]:
            with self.assertRaises(deck.Refuse):
                deck.dispatch({"action": action, "confirmed": True})
        self.run.assert_not_called()
        self.steam.assert_not_called()

    def test_validation_before_write(self):
        for key, value in [
            ("fps", 0),
            ("fps", 100),
            ("fps", "40;"),
            ("watts", 2),
            ("watts", 16),
            ("brightness", True),
            ("brightness", -1),
            ("extra", 3),
        ]:
            with self.assertRaises(deck.Refuse):
                deck.validate(self.state, {key: value})
        self.assertEqual(deck.percent(8, {"delta": -15}, 1), 1)
        self.assertEqual(deck.percent(93, {"delta": 10}), 100)
        with self.assertRaises(deck.Refuse):
            deck.percent(50, {"value": 20, "delta": 5})

    def test_profiles_restore_once_per_steam_profile(self):
        directory = self.enterContext(TemporaryDirectory())
        self.enterContext(patch.object(Path, "home", return_value=Path(directory)))

        def apply(state, values, raw=None):
            self.state.update(values)
            self.state["raw"] = raw if raw is not None else values["brightness"] / 100
            return values

        self.enterContext(patch.object(deck, "apply", side_effect=apply))
        original = self.state.copy()
        self.assertEqual(deck.dispatch({"action": "endurance"})["fps"], 40)
        self.assertEqual(self.state["watts"], 8)
        self.assertEqual(deck.dispatch({"action": "video"})["fps"], 60)
        self.state["profile"] = "11"
        with self.assertRaises(deck.Refuse):
            deck.dispatch({"action": "restore"})
        self.state["profile"] = "769"
        deck.dispatch({"action": "restore"})
        self.assertEqual(self.state, original)
        with self.assertRaises(deck.Refuse):
            deck.dispatch({"action": "restore"})

    def test_frames_are_not_the_cap(self):
        self.enterContext(patch.object(deck, "focus", return_value=(b":0", 1, 769)))
        self.assertIsNone(deck.fps()["measured_fps"])
        self.assertEqual(deck.dispatch({"action": "performance"})["fps_limit"], 90)

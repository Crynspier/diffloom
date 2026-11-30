import threading
import unittest
import diffloom


class DiffloomPythonBindingTest(unittest.TestCase):
    def test_abi_version(self) -> None:
        self.assertGreaterEqual(diffloom.abi_version(), 3)

    def test_diff_and_unicode(self) -> None:
        self.assertEqual(
            diffloom.diff("hello world", "hello brave world"),
            [(0, "hello "), (1, "brave "), (0, "world")],
        )
        self.assertEqual(
            diffloom.diff("zażółć 😀", "zażółć 😎"),
            [(0, "zażółć "), (-1, "😀"), (1, "😎")],
        )

    def test_match_exact_fuzzy_and_negative(self) -> None:
        self.assertEqual(diffloom.match_main("hello brave world", "brave", 0), 6)
        self.assertEqual(diffloom.match_main("hello brve world", "brave", 6), 6)
        self.assertEqual(diffloom.match_main("zzzzzzzzzz", "abcde", 0), -1)

    def test_patch_roundtrip_and_fuzzy_apply(self) -> None:
        old = "The quick brown fox jumps over the lazy dog."
        new = "The quick red fox jumps over the lazy dog."
        patch = diffloom.patch_make(old, new)
        self.assertIn("@@ ", patch)
        self.assertNotIn("%20", patch)

        res = diffloom.patch_apply(patch, "The quick brown fox leaps over the lazy dog.")
        self.assertEqual(res.text, "The quick red fox leaps over the lazy dog.")
        self.assertEqual(res.applied, [True])

        miss = diffloom.patch_apply(patch, "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")
        self.assertEqual(miss.applied, [False])

    def test_malformed_patch_raises(self) -> None:
        with self.assertRaises(diffloom.DiffloomError):
            diffloom.patch_apply("@@ -1,1 +1,1 @@\n😀\n", "x")

    def test_multithreaded_error_isolation(self) -> None:
        errors: list[str] = []

        def worker(i: int) -> None:
            for _ in range(25):
                if i % 2 == 0:
                    res = diffloom.diff("hello world", "hello brave world")
                    assert res == [(0, "hello "), (1, "brave "), (0, "world")]
                else:
                    try:
                        diffloom.patch_apply("@@ -1,1 +1,1 @@\n😀\n", "x")
                    except diffloom.DiffloomError as exc:
                        errors.append(str(exc))

        threads = [threading.Thread(target=worker, args=(i,)) for i in range(6)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(len(errors), 75)


if __name__ == "__main__":
    unittest.main()

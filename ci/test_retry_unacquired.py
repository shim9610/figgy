"""When a finished run is run again."""
import unittest

from retry_unacquired import MAX_ATTEMPTS, decide, superseded

NOT_ACQUIRED = [{"message": "The job was not acquired by Runner of type hosted even after "
                            "multiple attempts"}]


def job(name, conclusion, runner="GitHub Actions 1"):
    return {"id": name, "name": name, "conclusion": conclusion, "runner_name": runner}


def annotations(table):
    return lambda j: table.get(j["id"], [])


class RetryTests(unittest.TestCase):
    def test_only_unacquired_jobs_retry(self):
        jobs = [job("ubuntu", "success"), job("macos / lib", "cancelled", runner=""),
                job("macos / picks", "cancelled", runner=None)]
        retry, _ = decide(1, jobs, annotations({"macos / lib": NOT_ACQUIRED,
                                                "macos / picks": NOT_ACQUIRED}))
        self.assertTrue(retry)

    def test_a_real_failure_is_left_red(self):
        jobs = [job("windows / main", "failure"), job("macos / lib", "cancelled", runner="")]
        retry, reason = decide(1, jobs, annotations({"macos / lib": NOT_ACQUIRED}))
        self.assertFalse(retry)
        self.assertIn("windows / main", reason)

    def test_other_cancellations_are_left(self):
        # Superseded by a newer push, or a job cancelled while it ran.
        jobs = [job("macos / lib", "cancelled", runner=""), job("ubuntu", "cancelled")]
        self.assertFalse(decide(1, jobs, annotations({}))[0])
        self.assertFalse(decide(1, jobs, annotations({"ubuntu": NOT_ACQUIRED}))[0])

    def test_attempts_are_bounded(self):
        jobs = [job("macos / lib", "cancelled", runner="")]
        table = annotations({"macos / lib": NOT_ACQUIRED})
        self.assertTrue(decide(MAX_ATTEMPTS - 1, jobs, table)[0])
        self.assertFalse(decide(MAX_ATTEMPTS, jobs, table)[0])

    def test_green_run_is_left(self):
        self.assertFalse(decide(1, [job("ubuntu", "success")], annotations({}))[0])

    def test_a_replaced_run_is_left(self):
        # A newer push started another run of the same pull request; re-running
        # this one would cancel it (ci.yml's concurrency group).
        self.assertTrue(superseded({"id": 10}, 12))
        self.assertFalse(superseded({"id": 12}, 12))
        self.assertFalse(superseded({"id": 12}, None))


if __name__ == "__main__":
    unittest.main()

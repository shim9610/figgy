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
        def pr(i, number, branch="main", head="o/figgy"):
            return {"id": i, "event": "pull_request", "head_branch": branch,
                    "head_repository": {"full_name": head},
                    "pull_requests": [{"number": number}] if number else []}
        self.assertTrue(superseded(pr(10, 7), [pr(12, 7)]))
        self.assertFalse(superseded(pr(12, 7), [pr(10, 7), pr(12, 7)]))
        # The pull_requests list may name other open pull requests on the
        # same commit; the head repository and branch decide.
        self.assertTrue(superseded(pr(10, 7), [pr(12, None)]))
        # A fork's branch of the same name does not replace it.
        self.assertFalse(superseded(pr(10, None, head="a/figgy"), [pr(12, None, head="b/figgy")]))
        self.assertFalse(superseded(pr(10, 7, branch="x"), [pr(12, 7, branch="y")]))
        # Every dispatched run shares one group.
        d = lambda i, b: {"id": i, "event": "workflow_dispatch", "head_branch": b}
        self.assertTrue(superseded(d(10, "x"), [d(12, "y")]))

if __name__ == "__main__":
    unittest.main()

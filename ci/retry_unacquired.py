"""Re-run a `Rust packages` run whose only red jobs never got a runner.

GitHub cancels a job that no hosted runner picked up ("The job was not
acquired by Runner of type hosted even after multiple attempts"); in
December 2026 that happened to most macOS arm64 jobs, even when only one or
two were queued. Such a job ran no test, so the run says nothing about it.
This script, run by `.github/workflows/retry-unacquired.yml` once a run
ends, asks GitHub to run the failed and cancelled jobs again, but only when
every job that did not pass is such a cancellation: a run with a real failure
is left as it is, so a retry never turns a red test green. It gives up after
`MAX_ATTEMPTS` attempts of the same run and then the run stays red. A run
that a newer run in the same concurrency group (same pull request, or
any later dispatch) has replaced is left
as well: `ci.yml` cancels a run in progress for the same pull request, so
re-running the old one would cancel the current head's checks.
"""
import json
import os
import subprocess
import sys

MAX_ATTEMPTS = 4
NOT_ACQUIRED = "was not acquired by Runner"


def gh(*args):
    out = subprocess.run(["gh", "api", *args], check=True, capture_output=True, text=True)
    return json.loads(out.stdout) if out.stdout.strip() else None


def unacquired(job, annotations):
    """A job that GitHub cancelled because no runner picked it up."""
    return (job["conclusion"] == "cancelled" and not job.get("runner_name")
            and any(NOT_ACQUIRED in a.get("message", "") for a in annotations))


def decide(attempt, jobs, annotations_of):
    """Return (retry, reason). `annotations_of(job)` lists a job's annotations."""
    if attempt >= MAX_ATTEMPTS:
        return False, f"attempt {attempt} is the last one ({MAX_ATTEMPTS})"
    red = [j for j in jobs if j["conclusion"] not in ("success", "skipped", "neutral")]
    if not red:
        return False, "nothing to run again"
    other = [j["name"] for j in red if not unacquired(j, annotations_of(j))]
    if other:
        return False, "red for another reason: " + ", ".join(sorted(other))
    return True, "never got a runner: " + ", ".join(sorted(j["name"] for j in red))


def concurrency_key(run):
    """What stands for `ci.yml`'s concurrency group: a pull request's head
    repository and branch (every run of one pull request shares them, while
    the run's `pull_requests` list can name other open pull requests on the
    same commit), or one group for every dispatched run. Two pull requests
    from one head branch share a key; that only skips a retry, which is the
    safe side."""
    if run["event"] != "pull_request":
        return (run["event"],)
    head = (run.get("head_repository") or {}).get("full_name")
    return ("pull_request", head, run["head_branch"])


def superseded(run, others):
    """Whether a newer run in the same concurrency group exists."""
    key = concurrency_key(run)
    return any(o["id"] > run["id"] and concurrency_key(o) == key for o in others)


def main():
    repo, run_id = os.environ["GITHUB_REPOSITORY"], os.environ["RUN_ID"]
    run = gh(f"repos/{repo}/actions/runs/{run_id}")
    attempt = run["run_attempt"]
    others = gh(f"repos/{repo}/actions/workflows/{run['workflow_id']}/runs"
                f"?event={run['event']}&per_page=100")["workflow_runs"]
    if superseded(run, others):
        print(f"run {run_id} attempt {attempt}: leave (a newer run replaced it)")
        return 0
    jobs, page = [], 1
    while True:
        batch = gh(f"repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs"
                   f"?per_page=100&page={page}")["jobs"]
        jobs += batch
        if len(batch) < 100:
            break
        page += 1
    retry, reason = decide(attempt, jobs,
                           lambda j: gh(f"repos/{repo}/check-runs/{j['id']}/annotations"))
    print(f"run {run_id} attempt {attempt}: {'retry' if retry else 'leave'} ({reason})")
    if retry:
        gh("-X", "POST", f"repos/{repo}/actions/runs/{run_id}/rerun-failed-jobs")
    return 0


if __name__ == "__main__":
    sys.exit(main())

# Glossary

Familiar's own words, from `dev/design.md`, which owns their full meaning. Use them in code, issues and PRs. A change that brings in a new term adds it here.

| Term | Meaning | Avoid |
| --- | --- | --- |
| problem | What `fam` reports about the code: a code, a location, a title, a reason and fixes | error, diagnostic, warning (Familiar has no warnings) |
| tool error | `fam` itself couldn't do what was asked, such as an unknown command. It exits 2 | problem, failure |
| problem code | A problem's fixed id, as in `FAM0031` | error code |
| source | A `.fam` file below the project that `fam check` reads | |
| case file | A source in `tests/fam/cases/` that marks the problems each of its lines has. The tests in one with no mark run too | |
| syntax tree | The tree `fam` parses a source into. It keeps every character, so it prints back the source exactly | AST |
| the one format | How every source is laid out, computed from its syntax tree. `fam fmt` writes it | style |
| format problem | The problem a source has when its text isn't what `fam fmt` would write | |
| declaration line | A line that starts with a declaration keyword, after `private` or `export` if either is there, and then a word or a string. It starts a new declaration, even inside a broken one | |
| header line | A line under a declaration's first line and before its body that says more about it, such as `uses Directory` or `access public` | |
| signature | What a function says to the code that calls it: its name, its parameters, its result and its header lines | |
| function test | A test that calls functions, and no route, tool or main | |
| full run | A run of `fam test` with no text, or an empty one, so every test runs | |
| reserved word | A word that nothing can have as its name, such as `match`. `type` isn't one, since it is a keyword only where one is expected | |
| link | A symbolic link or junction. `fam` never follows one | symlink |
| hard link | Another name for the same file, in any folder. It isn't a link. `fam` never writes a source that has one | |
| jail | The container the hostile-repository suite runs `fam` in, with no network and only the project to write to | sandbox, which the design uses for providers |
| lint | A problem about legal code that is likely a mistake. It fails `check` but lets `test` and `dev` run | warning |
| habit | A form brought from another language, reported with the Familiar form and a fix | anti-pattern |
| safe fix | A fix `fam check --fix` applies, because calling code sees no change, a full `fam test` needs nothing new and it adds no problem | auto-fix |
| problem details | The RFC 9457 body the runtime sends a client. Unrelated to a problem | error response |
| failure | An expected outcome that isn't success, which calling code handles | error, exception |
| fault | A bug or a broken limit. It ends the request with a 500 | crash, panic, exception |
| refusal | A request turned away, by a runtime step or by code that checks the caller | rejection, denial |
| caller refusal | A refusal that needs its own test | auth check |
| check of the caller | A comparison, a `Bool` call or read, or a `match` pattern that reads the caller and reaches a caller refusal. Some refusal test must need it | auth condition |
| outage | A required audit record that can't be written, and in Data an outside system still down after retries. It ends the request with a 503 | downtime |
| budgets | A request's fixed time and memory limits | quota, timeout setting |
| safe point | A loop back-edge or a call, where the machine checks budgets and may stop | checkpoint |
| service | A named set of operations a function names in `uses`, such as `Clock` | interface, dependency |
| operation | One call a service offers | method |
| provider | What implements a service or a way in: a `provide` block, or a native provider behind an `external` | implementation, adapter |
| stand-in | The local version of a service or a way in that `fam dev` uses | mock, stub |
| way in | What proves who is calling and gives the route an `Identity` | auth scheme, authenticator |
| access | The `access` line that opens an `api` block: `public`, `authenticated` or `authorized` | auth level |
| access list | The list a file system keeps of who may open a file, beyond its mode | ACL |
| caller function | The function a block's `caller` line names, which turns an `Identity` into the app's record of the caller | middleware |
| scope | What a route needs from a way in that gives scopes, as in `scope BookingsWrite` | permission |
| trailing words | Words after a route's expression or an operation's failures, such as `status 201` | modifiers |
| facts | What `fam check` writes to `build/facts.json`: every declaration and what it depends on | metadata, manifest |
| deployment value | A value that differs between deployments, which never reaches Familiar code | setting, config |
| language version | The `language` line in `fam.project`, as in `language 0.1` | edition |
| program version | One immutable compiled program, which a request runs to its end | build |
| first look | The design's opening example, `people.fam` and `directory.fam`, and the acceptance app for the first release | demo, sample |
| stage | One part of the build sequence, ending in a program that runs, numbered as in `1.01` | phase, milestone, roadmap step |
| roadmap step | One of the roadmap's parts after the first release, such as Data or Jobs, which a ship mark names | stage, phase |
| request step | One of the fixed steps the runtime runs on every request, in the order The api block gives | middleware, pipeline stage |

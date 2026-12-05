# The security read

Every change to `dev/design.md` and every `fam` release gets a security read against this list, as the design's opening says. One reviewer answers each question for the change, quoting the lines it read.

1. Can code now reach something outside the process? Is it a service in `uses`, with a target no request value can choose?
2. Does any text now flow from a request into something that parses it: a path, an argument, a URL, a query, a header, a log, a terminal, a page?
3. Are there two ways to write the new thing where both pass `check` and `test` and one is exploitable? What makes the unsafe one fail?
4. What does a test fake here, and can the fake hide the defect? Authorization done inside a provider is the standing example.
5. Can an unproven caller, or one caller, make any new state grow: a store, a cache, a log, an audit trail?
6. Does a status, a body or a timing difference tell a caller something new?
7. Is there a new setting, override or escape hatch? Who can set it? Code never can.
8. What can a hostile repository or package now make `fam` do: read or write outside the project, run something, hang, open a connection, print text that steers a terminal or an agent?
9. Is the new security fact in facts, and is loosening it in `fam changes`' widening list?
10. Which standard covers it (RFC, OWASP, CWE), and is there a test that tries the attack?
11. Does the list of guarantees in Security model need a line added or reworded?

These public test-only credentials serve deterministic loopback TLS regressions.
The server certificate is valid only for `localhost`, signed by the test CA;
its server private key is deliberately public. The CA private key was discarded.
Never install this CA in production or use the server key for anything else.
No test adds this CA to system trust. Tests select it only in disposable subprocesses.

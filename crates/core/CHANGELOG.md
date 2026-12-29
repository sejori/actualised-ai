# Changelog

## [0.1.6](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.5...actualised-core-v0.1.6) (2026-12-29)


### Bug Fixes

* **ci,wasm:** fix wasm32 build, pnpm lockfile installs, and release-please publish triggers ([#43](https://github.com/sejori/actualised-ai/issues/43)) ([6f191e1](https://github.com/sejori/actualised-ai/commit/6f191e1643df14c081f69334cf6d04d3d9cd5c32))

## [0.1.5](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.4...actualised-core-v0.1.5) (2026-12-29)


### Features

* **core:** add GuardedWorkspaceProvider and QualityGateRegistry release primitives ([#41](https://github.com/sejori/actualised-ai/issues/41)) ([7b0ee8a](https://github.com/sejori/actualised-ai/commit/7b0ee8abd4851b814fba43b01938ec8bc628fc8b))

## [0.1.4](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.3...actualised-core-v0.1.4) (2026-12-28)


### Features

* **messaging:** add pluggable queue-based agent messaging, org-chart context, and cost tracking ([#39](https://github.com/sejori/actualised-ai/issues/39)) ([26d6e09](https://github.com/sejori/actualised-ai/commit/26d6e09045346539ef85dadee459f82cd52219f8))
* **runtime:** remove SurrealDB, add browser localStorage snapshots and workerd Durable Objects ([#40](https://github.com/sejori/actualised-ai/issues/40)) ([3d04575](https://github.com/sejori/actualised-ai/commit/3d04575ef2bf779f191d7985ddce7898654c1e9c))

## [0.1.3](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.2...actualised-core-v0.1.3) (2026-10-30)


### Features

* **vcs:** add file_exists to WorkspaceProvider and document release-please workflow ([#32](https://github.com/sejori/actualised-ai/issues/32)) ([9f39a15](https://github.com/sejori/actualised-ai/commit/9f39a15f8ec52e44ba87e20c196c4e6608ed39f5))

## [0.1.2](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.1...actualised-core-v0.1.2) (2026-10-30)


### Features

* **core:** inspection tool rate-limiting and anti-loop guards ([f9dd48b](https://github.com/sejori/actualised-ai/commit/f9dd48b56deb6478aa969fb1e580b905928c25fc))
* **vcs:** implement autonomous DAG stages, refactor barrier locks, and sub-agent git merge workflow (v0.1.2) ([e025911](https://github.com/sejori/actualised-ai/commit/e025911afa0c63643a02366a05c086a3670670f0))
* **vcs:** introduce extensible WorkspaceProvider with LocalGitWorkspaceProvider and canonical path normalization ([#31](https://github.com/sejori/actualised-ai/issues/31)) ([ba79648](https://github.com/sejori/actualised-ai/commit/ba79648abb87daefa86e1e321f97d2c76b3833f1))

## [0.1.1](https://github.com/sejori/actualised-ai/compare/actualised-core-v0.1.0...actualised-core-v0.1.1) (2026-10-25)


### Features

* Add complex graph team, dynamic agents, and Gemini function calling ([7091555](https://github.com/sejori/actualised-ai/commit/70915552379f47df5bc3ad4c94fde94a604481f6))
* add github action for continuous cloud run deployment ([7bd7cfd](https://github.com/sejori/actualised-ai/commit/7bd7cfd6de2cb759b4fafb31adf638db3876a9a7))
* add github auth token and repo url to settings ui and backend config parsing ([f03240d](https://github.com/sejori/actualised-ai/commit/f03240dac343c4998e2db8603f3729fb86b1a699))
* Add OpenAI support, generic inference API key, and dynamic models list ([bdbe637](https://github.com/sejori/actualised-ai/commit/bdbe63751623d1b3f90a0f94ca3f579c7ac7cc66))
* add provider tool configuration support ([88fe234](https://github.com/sejori/actualised-ai/commit/88fe234aae287bb5c4d87851d2243a46544c104c))
* add send_message tool and webhook loop timeout warning ([bfdb5f9](https://github.com/sejori/actualised-ai/commit/bfdb5f90fcec5845ec8e7f982099deac83031c74))
* Add WASM core compatibility and scaffold SolidJS web UI ([75cc135](https://github.com/sejori/actualised-ai/commit/75cc1352e830bbb90d3f61c8f210ad7d7f7eaf89))
* agent editing, continuous inference, tool library and dropzone ([905ebe3](https://github.com/sejori/actualised-ai/commit/905ebe38b881e21b36b6b50ab4461e02da6b310f))
* agent hierarchy swapping and UI updates ([8e56e8a](https://github.com/sejori/actualised-ai/commit/8e56e8a3c0a282e505503bc35579b6d09d6cc0cc))
* **core:** add Doubleword provider support and per-agent model/temperature routing ([e5e7da8](https://github.com/sejori/actualised-ai/commit/e5e7da87481461a71120088b30bbc606f24ecfec))
* **core:** Doubleword AI provider & per-agent model/temperature routing ([1bff92e](https://github.com/sejori/actualised-ai/commit/1bff92e316bb92dd93ed0c44367ec5cf51c66c8d))
* **core:** Doubleword JSONL batch API engine & autonomous completion poller ([2a1c46c](https://github.com/sejori/actualised-ai/commit/2a1c46c207cb19bcb7aa269b416932360c600194))
* **core:** Doubleword JSONL batch API engine, agent tools, and completion turn poller ([c54d104](https://github.com/sejori/actualised-ai/commit/c54d104c6c90187f300f2d85acc5b806b2d35c49))
* **core:** Rust-first architecture, clean workspace, and crates.io CD release pipeline ([ffbcdd5](https://github.com/sejori/actualised-ai/commit/ffbcdd5e38960faff898d85cfcd1344988adc313))
* **core:** Rust-first architecture, clean workspace, and crates.io CD release pipeline ([16d48b0](https://github.com/sejori/actualised-ai/commit/16d48b08cc1f8c69444957561128dbf771b91bc1))
* implement bring-your-own-bot telegram architecture and backend settings persistence ([ee6e80f](https://github.com/sejori/actualised-ai/commit/ee6e80fb1373743055b84722f2c393122406c426))
* implement github webhook endpoints and sync issues to db cache ([7fdb27d](https://github.com/sejori/actualised-ai/commit/7fdb27dfa6d9b382a86dea3e9d32cf9767013f40))
* implement self-developing multi-agent architecture and cloud run infrastructure ([082f07b](https://github.com/sejori/actualised-ai/commit/082f07be834c43489b90fd19e04935dc79bb88b1))
* implement telegram notify tool, telegram webhook, and read_memory tool with prompt cache optimization ([38764ff](https://github.com/sejori/actualised-ai/commit/38764ff6a7cf3f56de722b2d59cd291c48db1912))
* inference queue ([297b569](https://github.com/sejori/actualised-ai/commit/297b569bc384304d7fe70edfd7d58207810a17ff))
* inference settings ([73a3093](https://github.com/sejori/actualised-ai/commit/73a3093605c6c51cd8d06eb0f70ac82478daef25))
* initial UI ([9465432](https://github.com/sejori/actualised-ai/commit/94654328bd150ffaf93480af578d95c1234af80b))
* Integrate SurrealKV for persistent graph topology (Resolves [#2](https://github.com/sejori/actualised-ai/issues/2)) ([bafef9b](https://github.com/sejori/actualised-ai/commit/bafef9b778c8d25d9762b09540812099c0223b8e))
* migrate agent inference tools from shared files to github vcs issues ([76e3f15](https://github.com/sejori/actualised-ai/commit/76e3f15180b9991d1609455830b46aab2da880c9))
* multi-company sidebar and switching logic ([8307390](https://github.com/sejori/actualised-ai/commit/830739073f1bb9f92b0910e0426694aaee9b03e1))
* multi-tenancy authentication UI and backend routing ([97d302e](https://github.com/sejori/actualised-ai/commit/97d302e7758efd373a32691fec0672f670ed7c07))
* phase 1 and 2 of github repository and issue trait migrations ([5dbfc3a](https://github.com/sejori/actualised-ai/commit/5dbfc3aae0f26c100e938feb828507079fdcea36))
* run companies continuously on the server ([c307ea9](https://github.com/sejori/actualised-ai/commit/c307ea9df9c6cc0e4730542bbbafb2f1e61ce2d3))
* setup E2E tests, expose custom tool executor, fix server init ([f2985e6](https://github.com/sejori/actualised-ai/commit/f2985e69758438f9a66d3107ca242f8d0d6b17ea))
* **tests:** add automated batch unit tests and complete Phase 3 verification ([03c706c](https://github.com/sejori/actualised-ai/commit/03c706c0b79af5e77d28513ea118c7bb8e0f51b8))
* **tests:** automated batch unit tests & complete Phase 3 verification ([14e8b17](https://github.com/sejori/actualised-ai/commit/14e8b17469ee6b31e1435001861e8e4d263d3bae))
* unify company state across cloud and browser ([249e767](https://github.com/sejori/actualised-ai/commit/249e7671bb65f42958c42ed44938deffad9d0b09))


### Bug Fixes

* add create permission to schema and correctly relink null company_ids on set_company_name ([0506b81](https://github.com/sejori/actualised-ai/commit/0506b8149e3d66d039e32ad3f05590fef83ba199))
* add serde aliases to InferenceConfig for web UI camelCase parity ([4ed49c8](https://github.com/sejori/actualised-ai/commit/4ed49c852a4316e03f31a10ba46263a3038c7163))
* additional test suite ID fixes for missing prefix ([1f7696d](https://github.com/sejori/actualised-ai/commit/1f7696d22fd0dc8a0a99cb53014424618b15052e))
* assert correct root history in agent sleep test ([67dc768](https://github.com/sejori/actualised-ai/commit/67dc768471f706fbfb8b2528a84ddded04343fd5))
* **ci:** use in-memory database for core test ([ef3cf2f](https://github.com/sejori/actualised-ai/commit/ef3cf2f7932b05d97c9619431bf34aa38a5ae6c7))
* coalesce null Option&lt;Vec&lt;T&gt;&gt; fields to NONE in SELECT queries ([34475bd](https://github.com/sejori/actualised-ai/commit/34475bde5ad35be6d8a59172ad5751f19b4ab14f))
* conditionally compile reqwest timeouts for WASM target ([bbd92e1](https://github.com/sejori/actualised-ai/commit/bbd92e17bced503c1a8b2ed1edcb170c2ad7c002))
* **core:** avoid casting null company_id in RLS permissions ([e1dcbe3](https://github.com/sejori/actualised-ai/commit/e1dcbe3f717604192c8209cc338408e992842cca))
* **core:** coalesce missing agent name and role in surrealql to fix hydration crash ([8541757](https://github.com/sejori/actualised-ai/commit/85417574e3200b6ea1be35362ad68bb11bbf28d3))
* **core:** ensure correct hydration and mutation of agent parent_ids to restore tree hierarchy ([9efdf59](https://github.com/sejori/actualised-ai/commit/9efdf59850d15651aae8e74d440a281473851a24))
* **core:** fix syntax error and record casting in delete_company query ([2ac5c3a](https://github.com/sejori/actualised-ai/commit/2ac5c3ad1ca36fce3f171fc18911da7d6e19f0c5))
* **core:** remove record::id() from parent_id hydration to prevent runtime type errors on strings ([2966f1b](https://github.com/sejori/actualised-ai/commit/2966f1b0812857337b421e1f8bc1ce9a02091396))
* **core:** update RLS and hydration queries to use dynamic type::string and change UPDATE to UPSERT ([ff09956](https://github.com/sejori/actualised-ai/commit/ff099562a7157ce061f7b42cedf35ed329484e3b))
* **core:** use  subquery for string comparison RLS to avoid casting errors on nulls ([d16d476](https://github.com/sejori/actualised-ai/commit/d16d47625acce1495877aa3d3013ba8e05a30fac))
* **core:** use type::thing for safe null string record casting in RLS ([5fe3b0e](https://github.com/sejori/actualised-ai/commit/5fe3b0e608cb4d8e21dca9d07df3bbec29077210))
* force schema definition to overwrite existing permissions ([1e3b582](https://github.com/sejori/actualised-ai/commit/1e3b5821a83169a39eec0941cedfb6e58bd688cc))
* load agent config in webhooks and support env var api keys ([2af901d](https://github.com/sejori/actualised-ai/commit/2af901d83ec6b26319c7276a54954c747e517905))
* make agent ID comparisons prefix-agnostic to fix Telegram message handling ([fbeddb3](https://github.com/sejori/actualised-ai/commit/fbeddb3c65fec12c8356a59b1d3c051ae96d3f75))
* normalize tool schemas for Gemini ([df9231d](https://github.com/sejori/actualised-ai/commit/df9231dc04100083c62bb9e762aafcb2995f62be))
* only run inference for agents with new inputs to prevent token burn ([48acb5c](https://github.com/sejori/actualised-ai/commit/48acb5c7848baba7598310ebe8b7cb284bc3da1d))
* orchestrator error bubbling and telegram webhook testing ([15cded2](https://github.com/sejori/actualised-ai/commit/15cded2364dd5d5dec9c122a63d22ca5933b0b33))
* orchestrator error recovery and ts loop history ([c746989](https://github.com/sejori/actualised-ai/commit/c7469894893996a2990e9f78e2febcc1ddb46d6b))
* parse Gemini multipart responses ([19ffa07](https://github.com/sejori/actualised-ai/commit/19ffa0759fbf622d69cdbee334dea4b7ed2ed28d))
* prevent IAM errors by only running schema init for root users ([48e082e](https://github.com/sejori/actualised-ai/commit/48e082e4aeca31c65ec9909d81a542f4c6369fb1))
* record type casting for surrealdb and queue_message agent id mapping ([c22d5b5](https://github.com/sejori/actualised-ai/commit/c22d5b51a5f9b643099629d863902b1935b7e5fc))
* remove invalid surrealdb feature protocol-wss ([5204703](https://github.com/sejori/actualised-ai/commit/5204703ace7b64a0d2d7f06a4e3da656d201db50))
* remove unstable kv-surrealkv feature ([fd2d21d](https://github.com/sejori/actualised-ai/commit/fd2d21df092c3e3bccdb2a58ac91a8a0ef7eca93))
* replace deprecated type::thing with type::record in surrealdb queries ([ea61dd2](https://github.com/sejori/actualised-ai/commit/ea61dd2357485be3f5acb6421756912c5e37da8c))
* resolve borrow checker error in state.rs ([d57335b](https://github.com/sejori/actualised-ai/commit/d57335bbd975c64757558fade3dc1ce911a98054))
* resolve napi-rs bindings import path ([0151234](https://github.com/sejori/actualised-ai/commit/015123419ac851d9626dd20a86163c6c5a4f92ba))
* resolve unassigned target syntax error in state hydration fallback ([043be63](https://github.com/sejori/actualised-ai/commit/043be63abd425462d260153f44e3f0b68ab154e9))
* resolve wasm32 compilation errors in core traits and wrappers ([64b249a](https://github.com/sejori/actualised-ai/commit/64b249a51477015acabd6be2ae67b1791f7d558e))
* restore missing native methods and typescript definitions for github webhooks ([fc805a3](https://github.com/sejori/actualised-ai/commit/fc805a3d96cf6a3a2ca0cfb742b6752f3a02f59e))
* surrealdb 3.2.4 update ([ca6054e](https://github.com/sejori/actualised-ai/commit/ca6054e8562df85e6afe629050a3d9374a1169c7))
* surrealdb hydration failure when parent_id is null ([88f889e](https://github.com/sejori/actualised-ai/commit/88f889ed6eb044a783e9e723b7e8c0f1027202cf))
* surrealdb v2 parent_id hydration expected record but found NONE ([bd85143](https://github.com/sejori/actualised-ai/commit/bd851432d6c0abf89a16e79ab68a3bf96fbbbcee))
* target_id logic and RecordId casting inside update_agent ([9cbf5ec](https://github.com/sejori/actualised-ai/commit/9cbf5ec2f5f817366e9cfc38d6b69ecb291cceab))
* test suite and agent prefixes to align with target_id fixes ([83e151f](https://github.com/sejori/actualised-ai/commit/83e151f12912581215e9e9fa11240dfbc17cda21))
* tests ([36110a4](https://github.com/sejori/actualised-ai/commit/36110a4f6c05855815bb4d6bffffdfad05c44707))
* UI adjustments ([2d34777](https://github.com/sejori/actualised-ai/commit/2d34777ef63ea7688ca404fc61b827238ccb0e86))
* update inspect_company tool description to prevent loop calls ([ec22161](https://github.com/sejori/actualised-ai/commit/ec22161d936a7be5611b22f0f0efdbebea455e83))
* update tests to include target_company and company_id arguments ([e0d1438](https://github.com/sejori/actualised-ai/commit/e0d1438833186a9d6bd1e6d3b25222e25dbeb00a))
* use DEFINE TABLE OVERWRITE to ensure schema permissions are properly updated on boot ([f7a4729](https://github.com/sejori/actualised-ai/commit/f7a4729e30302cae1cbd6d90a43a7bd57e0a7b06))
* use IF NOT EXISTS for DEFINE ACCESS to prevent JWT key rotation on cold start ([a26bfa9](https://github.com/sejori/actualised-ai/commit/a26bfa9f119099b8e60e33bcca943bfcd3a1a35c))
* use IF NOT EXISTS for DEFINE ACCESS to prevent JWT key rotation on cold start ([48bcccd](https://github.com/sejori/actualised-ai/commit/48bcccd0f85a991d263a48bf8d881dc4c7e35687))
* use NONE instead of null for parent_id query to correctly deserialize into Option in rust ([9d7f5b1](https://github.com/sejori/actualised-ai/commit/9d7f5b1d2d50efac49c9ae834ded7d1d26b35581))
* use record::id(parent_id) in SELECT and normalise companyId to record prefix ([d433df0](https://github.com/sejori/actualised-ai/commit/d433df0229bb6a385f23d7c209c3abd0b241faa1))
* use type::is_record instead of type::is::record for surrealdb queries ([1fad6cb](https://github.com/sejori/actualised-ai/commit/1fad6cb88e987f8d944ad525f4407d6a4299498b))
* use valid Gemini AUTO tool config ([3824b7a](https://github.com/sejori/actualised-ai/commit/3824b7afa861ef29b0583889cf8ff15615fa0405))
* **web-ui:** repair agent creation workflow ([e0803fb](https://github.com/sejori/actualised-ai/commit/e0803fbdaa0dc035f74d660d647f34a683812664))

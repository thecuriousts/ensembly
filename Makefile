# Liturgy Guard task runner. Cargo has no scripts table.

.PHONY: liturgy-bdd liturgy-tdd liturgy-mbt liturgy-pbt liturgy-mutate \
	liturgy-coverage liturgy-crap liturgy-formal liturgy-rc liturgy-guard \
	install-liturgy-hooks

liturgy-bdd:
	bash scripts/liturgy-guard-bdd.sh

liturgy-tdd:
	bash scripts/liturgy-guard-tdd.sh

liturgy-mbt:
	bash scripts/liturgy-guard-mbt.sh

liturgy-pbt:
	bash scripts/liturgy-guard-pbt.sh

liturgy-mutate:
	bash scripts/liturgy-guard-mutate.sh

liturgy-coverage:
	bash scripts/liturgy-guard-coverage.sh

liturgy-crap:
	bash scripts/liturgy-guard-crap.sh

liturgy-formal:
	bash scripts/liturgy-guard-formal.sh

liturgy-rc:
	bash scripts/liturgy-guard-rc.sh

liturgy-guard:
	bash scripts/liturgy-guard.sh

install-liturgy-hooks:
	bash scripts/liturgy-guard-install-hooks.sh

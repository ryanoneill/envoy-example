.PHONY: build test clean docker-build kind-create kind-delete deploy undeploy test-filter help

IMAGE_NAME := envoy-filter
CLUSTER_NAME := envoy-filter-test

help:
	@echo "Available targets:"
	@echo "  build        - Build the Rust dynamic module"
	@echo "  test         - Run Rust unit tests"
	@echo "  clean        - Clean build artifacts"
	@echo "  docker-build - Build Docker image with Envoy and module"
	@echo "  kind-create  - Create Kind cluster"
	@echo "  kind-delete  - Delete Kind cluster"
	@echo "  deploy       - Deploy to Kind cluster"
	@echo "  undeploy     - Remove deployment from Kind cluster"
	@echo "  test-filter  - Test the deployed filter"
	@echo "  all          - Build, create cluster, and deploy"

build:
	cargo build --release

test:
	cargo test

clean:
	cargo clean

docker-build: build
	docker build -t $(IMAGE_NAME):latest .

kind-create:
	kind create cluster --config k8s/kind-config.yaml

kind-delete:
	kind delete cluster --name $(CLUSTER_NAME)

kind-load: docker-build
	kind load docker-image $(IMAGE_NAME):latest --name $(CLUSTER_NAME)

deploy: kind-load
	kubectl apply -f k8s/envoy-config.yaml
	kubectl apply -f k8s/deployment.yaml
	@echo "Waiting for pods to be ready..."
	kubectl wait --for=condition=ready pod -l app=envoy --timeout=120s
	kubectl wait --for=condition=ready pod -l app=httpbin --timeout=120s

undeploy:
	kubectl delete -f k8s/deployment.yaml --ignore-not-found
	kubectl delete -f k8s/envoy-config.yaml --ignore-not-found

test-filter:
	@echo "Testing filter - should see 'x-envoy-dynamic-module: hello-from-rust' header in response"
	curl -v http://localhost:8080/headers 2>&1 | grep -i "x-envoy-dynamic-module"

all: docker-build kind-create deploy
	@echo "Deployment complete. Test with: make test-filter"

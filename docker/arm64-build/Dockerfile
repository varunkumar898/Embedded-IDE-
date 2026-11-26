# ==============================================================================
# Embedded IDE ARM64 Linux Build Container
# Target Platform: linux/arm64 (Native on Windows on ARM with Docker Desktop)
# ==============================================================================

FROM --platform=linux/arm64 ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo
ENV PATH=/usr/local/cargo/bin:$PATH

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    cmake \
    ninja-build \
    make \
    gcc-arm-none-eabi \
    g++-arm-none-eabi \
    libnewlib-arm-none-eabi \
    libstdc++-arm-none-eabi-newlib \
    clang \
    llvm \
    lld \
    curl \
    git \
    python3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Install Rust toolchain and embedded target architectures
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable && \
    chmod -R a+w /usr/local/rustup /usr/local/cargo && \
    rustup target add \
        thumbv7m-none-eabi \
        thumbv7em-none-eabi \
        thumbv7em-none-eabihf \
        thumbv6m-none-eabi \
        thumbv8m.main-none-eabihf

WORKDIR /build_server

# Create unprivileged build user
RUN useradd -m -s /bin/bash builder \
    && mkdir -p /tmp/builds \
    && chown -R builder:builder /tmp/builds /build_server

# Copy HTTP build server script
COPY server.py /build_server/server.py
RUN chmod +x /build_server/server.py

USER builder

# No default secret; token must be supplied via -e BUILD_SERVER_TOKEN=...
ENV BUILD_SERVER_PORT=8080
ENV BUILD_TIMEOUT_SECONDS=120

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD python3 -c "import urllib.request; urllib.request.urlopen('http://localhost:8080/health')" || exit 1

ENTRYPOINT ["python3", "/build_server/server.py"]

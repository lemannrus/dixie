# Build environment for the Steam Deck (x86_64, SteamOS 3 / Arch, glibc >= 2.36).
# Debian bookworm's older glibc keeps the binary compatible with newer SteamOS.
FROM --platform=linux/amd64 rust:1-bookworm
RUN apt-get update \
 && apt-get install -y --no-install-recommends libasound2-dev pkg-config \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src

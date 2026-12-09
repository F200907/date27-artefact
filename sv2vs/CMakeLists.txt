cmake_minimum_required(VERSION 3.20)
project(SV2VS)

include(FetchContent)
FetchContent_Declare(
  slang
  GIT_REPOSITORY https://github.com/MikePopoloski/slang.git
  GIT_SHALLOW ON
  GIT_TAG 7ddf4059f79eff508dd486eb42fd650cdf320d52)
FetchContent_MakeAvailable(slang)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

file(GLOB_RECURSE SOURCES
    src/***.hpp
    src/***.cpp
)

add_executable(sv2vs ${SOURCES})


target_link_libraries(sv2vs PUBLIC slang::slang)

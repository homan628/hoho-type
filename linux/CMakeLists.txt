cmake_minimum_required(VERSION 3.18)
project(hohotype LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED YES)
set(CMAKE_CXX_EXTENSIONS OFF)
include(GNUInstallDirs)
include(CTest)
find_package(Fcitx5Core 5.0.20 REQUIRED)
find_package(nlohmann_json 3.8 REQUIRED)
find_package(Python3 3.11 REQUIRED COMPONENTS Interpreter)
find_program(CARGO cargo REQUIRED)
set(ROOT "${CMAKE_CURRENT_SOURCE_DIR}/..")
set(HOHO_CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo" CACHE PATH "Cargo build directory")
set(HOHO_DATA "${CMAKE_INSTALL_DATADIR}/hoho-type")
set(DOC "${CMAKE_INSTALL_DATADIR}/doc/fcitx5-hoho-type")
set(RUST_LIB "${HOHO_CARGO_TARGET_DIR}/release/libhoho.a")

# Let Cargo track incremental rebuilds, including files included by the Rust code.
add_custom_target(hoho-engine
    COMMAND "${CARGO}" build --locked --release -p hoho-ffi --target-dir "${HOHO_CARGO_TARGET_DIR}"
    WORKING_DIRECTORY "${ROOT}"
    BYPRODUCTS "${RUST_LIB}" VERBATIM)
add_library(hoho-adapter STATIC src/engine.cpp src/keys.cpp src/settings.cpp)
set_target_properties(hoho-adapter PROPERTIES POSITION_INDEPENDENT_CODE ON)
add_library(hohotype MODULE src/factory.cpp)
target_link_libraries(hohotype PRIVATE hoho-adapter)
set_target_properties(hohotype PROPERTIES PREFIX "" CXX_VISIBILITY_PRESET hidden
                      VISIBILITY_INLINES_HIDDEN YES)
add_dependencies(hoho-adapter hoho-engine)
target_compile_definitions(hohotype PRIVATE
    HOHO_DICT_DIR="${CMAKE_INSTALL_FULL_DATADIR}/hoho-type/dict")
target_include_directories(hoho-adapter PRIVATE "${ROOT}/include")
target_link_libraries(hoho-adapter PUBLIC Fcitx5::Core nlohmann_json::nlohmann_json
                      "${RUST_LIB}" ${CMAKE_DL_LIBS} pthread m)
target_link_options(hohotype PRIVATE -Wl,--exclude-libs,ALL -Wl,-z,defs)
target_compile_options(hoho-adapter PRIVATE -Wall -Wextra)
install(TARGETS hohotype LIBRARY DESTINATION "${CMAKE_INSTALL_LIBDIR}/fcitx5")
foreach(type addon inputmethod)
    install(FILES "${type}.conf" DESTINATION "${CMAKE_INSTALL_DATADIR}/fcitx5/${type}"
            RENAME hohotype.conf)
endforeach()

# Use the same explicit dictionary list as the other desktop builds.
file(STRINGS "${ROOT}/data/dictionary-files.txt" DICTIONARIES)
foreach(dict IN LISTS DICTIONARIES)
    install(FILES "${ROOT}/data/dict/${dict}" DESTINATION "${HOHO_DATA}/dict")
endforeach()
add_custom_target(hoho-notices ALL
    COMMAND "${Python3_EXECUTABLE}" -IB "${CMAKE_CURRENT_SOURCE_DIR}/notices.py"
            "${CMAKE_BINARY_DIR}/notices.json"
    WORKING_DIRECTORY "${ROOT}"
    BYPRODUCTS "${CMAKE_BINARY_DIR}/notices.json" VERBATIM)
add_dependencies(hoho-notices hoho-engine)
install(FILES "${CMAKE_BINARY_DIR}/notices.json" README.md DESTINATION "${DOC}")
install(FILES "${ROOT}/LICENSE" DESTINATION "${DOC}" RENAME copyright)

if(BUILD_TESTING)
    add_executable(keys-test tests/keys.cpp src/keys.cpp)
    target_include_directories(keys-test PRIVATE src "${ROOT}/include")
    target_link_libraries(keys-test PRIVATE Fcitx5::Utils)
    add_test(NAME keys COMMAND keys-test)
    add_executable(input-test tests/input.cpp)
    target_include_directories(input-test PRIVATE src)
    target_link_libraries(input-test PRIVATE hoho-adapter)
    add_test(NAME input COMMAND input-test "${ROOT}/data/dict")
endif()

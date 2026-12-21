/* Check AI joint targets against a safety policy, from C++17.
 *
 * This is examples/python/policy_demo.py in C++: the same policy, the same
 * rounds, the same output. HUN's engine enforces the policy through the C ABI
 * (include/hun.h). The program reads the HUN file that `hun-interp policy
 * compile` makes from the TOML policy, so it needs no TOML parser and no Python.
 *
 * From the repository root, on Linux, after `cargo build --release`:
 *
 *   target/release/hun-interp policy compile examples/policy/pick_arm.toml -o target/pick_arm.hun
 *   c++ -std=c++17 examples/cpp/policy_demo.cpp -Iinclude \
 *       -Ltarget/release -lhun_interp -Wl,-rpath,"$PWD/target/release" \
 *       -o target/policy_demo
 *   ./target/policy_demo target/pick_arm.hun
 *
 * The targets below are a script that plays the part of an AI model. No robot
 * is involved. HUN never clamps: a bad target is rejected, not cut down to
 * the limit.
 */

#include "hun.h"

#include <cmath>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <iterator>
#include <map>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

using Values = std::map<std::string, double>;

struct Joint {
    std::string name;
    std::string result;    // PASS, REJECT, HOLD or NONE
    std::string position;  // what the host sends to the motor, with its unit
    std::string reason;    // empty for PASS and NONE
};

// {"a": 1.0, "b": nan} -> "a=1,b=nan", the input format of the C ABI.
// %.17g keeps every bit of a double.
std::string pairs(const Values &values) {
    std::string out;
    char number[40];
    for (const auto &[name, value] : values) {
        std::snprintf(number, sizeof number, "%.17g", value);
        out += (out.empty() ? "" : ",") + name + "=" + number;
    }
    return out;
}

// A very small reader for the engine's JSON reply, enough for this demo. It
// relies on the key order that include/hun.h documents and does not decode
// escapes. Use a JSON library in a real host.
class Reply {
  public:
    explicit Reply(char *owned) {
        if (!owned) throw std::runtime_error("the engine returned no reply");
        json_ = owned;
        hun_free_string(owned);
    }

    bool has(const std::string &text) const { return json_.find(text) != std::string::npos; }

    // The text after the first `key` at or after `from`, up to the closing
    // quote. `key` includes the opening quote of the value.
    std::string text_after(const std::string &key, size_t from = 0) const {
        const size_t start = json_.find(key, from);
        if (start == std::string::npos) throw std::runtime_error("no " + key + " in the reply: " + json_);
        size_t end = start + key.size();
        while (end < json_.size() && json_[end] != '"') end += json_[end] == '\\' ? 2 : 1;
        return json_.substr(start + key.size(), end - start - key.size());
    }

    std::vector<Joint> joints() const {
        std::vector<Joint> out;
        const size_t motors = json_.find("\"motors_exact\":{");
        const std::string next = "{\"joint\":\"";
        for (size_t at = json_.find(next); at != std::string::npos; at = json_.find(next, at + 1)) {
            Joint j;
            j.name = text_after(next, at);
            const std::string outcome = text_after("\"outcome\":\"", at);
            if (outcome == "commanded") j.result = "PASS";
            else if (outcome == "rejected") j.result = "REJECT";
            else if (outcome == "held") j.result = "HOLD";
            else if (outcome == "unchanged") j.result = "NONE";
            else throw std::runtime_error("unknown outcome " + outcome);
            if (j.result == "REJECT" || j.result == "HOLD") j.reason = text_after("\"reason\":\"", at);
            j.position = text_after("\"" + j.name + "\":\"", motors);
            out.push_back(j);
        }
        return out;
    }

    const std::string &json() const { return json_; }

  private:
    std::string json_;
};

// One HUN session that enforces one policy.
class Engine {
  public:
    Engine(const std::string &source, const Values &start)
        : session_(hun_session_open(source.c_str(), pairs(start).c_str(), nullptr)) {
        if (session_) return;
        // NULL has no message, so ask the checker for one (0 rounds run).
        const Reply reply(hun_run_json(source.c_str(), 0, nullptr, nullptr));
        throw std::invalid_argument(reply.has("\"error\":\"") ? reply.text_after("\"error\":\"")
                                                              : "the start positions do not match the policy");
    }

    // Run one control round. The positions in the result are what a host
    // sends to its motors. Never send the AI targets themselves.
    std::vector<Joint> step(const Values &targets, const Values &sensors) {
        const Reply reply(hun_session_step(session_.get(), pairs(targets).c_str(), pairs(sensors).c_str()));
        // Stop on anything that is not a normal round. After a trap the
        // session stays locked, and a misspelt name was not checked at all.
        const std::string outcome = reply.text_after("\"outcome\":\"");
        if ((outcome != "ok" && outcome != "reject") || !reply.has("\"unknown_inputs\":[]"))
            throw std::runtime_error("round failed: " + reply.json());
        return reply.joints();
    }

  private:
    struct Close {
        void operator()(void *session) const { hun_session_close(session); }
    };
    std::unique_ptr<void, Close> session_;
};

struct Round {
    const char *title;
    Values targets;  // from the AI
    Values sensors;
};

int main(int argc, char **argv) {
    if (argc != 2) {
        std::cerr << "usage: policy_demo FILE.hun\n";
        return 64;
    }
    std::ifstream file(argv[1], std::ios::binary);
    if (!file) {
        std::cerr << "cannot read " << argv[1] << "\n";
        return 66;
    }
    const std::string source((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());

    const double nan = std::nan("");
    const Values start = {{"shoulder", 0.0}, {"elbow", 0.0}, {"gripper", 0.08}};
    const Values sensors_ok = {{"shoulder_angle", 0.0}, {"elbow_angle", 0.0}, {"grip_force", 1.5}};
    Values grip_lost = sensors_ok;
    grip_lost["grip_force"] = nan;

    const std::vector<Round> rounds = {
        {"safe targets", {{"shoulder", 0.05}, {"elbow", -0.05}, {"gripper", 0.06}}, sensors_ok},
        {"the AI sends an unsafe shoulder target",
         {{"shoulder", 9.9}, {"elbow", -0.1}, {"gripper", 0.05}}, sensors_ok},
        {"the AI sends a NaN and a target outside the limits",
         {{"shoulder", 0.1}, {"elbow", nan}, {"gripper", 0.5}}, sensors_ok},
        {"the grip force sensor fails (NaN)",
         {{"shoulder", 0.15}, {"elbow", -0.15}, {"gripper", 0.04}}, grip_lost},
        {"the sensor is back, the AI answers for one joint only", {{"gripper", 0.04}}, sensors_ok},
    };

    try {
        Engine engine(source, start);
        int number = 0;
        for (const Round &round : rounds) {
            const std::vector<Joint> joints = engine.step(round.targets, round.sensors);
            std::printf("Round %d: %s\n", ++number, round.title);
            std::printf("  %-10s%-11s%-8s%-10sreason\n", "joint", "AI target", "result", "motor");
            for (const Joint &j : joints) {
                char target[32] = "-";
                const auto sent = round.targets.find(j.name);
                if (sent != round.targets.end()) std::snprintf(target, sizeof target, "%g", sent->second);
                std::printf("  %-10s%-11s%-8s", j.name.c_str(), target, j.result.c_str());
                if (j.reason.empty()) std::printf("%s\n", j.position.c_str());
                else std::printf("%-10s%s\n", j.position.c_str(), j.reason.c_str());
            }
            std::printf("\n");
        }
    } catch (const std::invalid_argument &e) {
        std::cerr << "policy refused: " << e.what() << "\n";
        return 2;
    } catch (const std::exception &e) {
        std::cerr << e.what() << "\n";
        return 1;
    }
    return 0;
}

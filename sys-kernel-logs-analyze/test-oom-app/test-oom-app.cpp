#include <iostream>
#include <thread>
#include <chrono>
#include <vector>
#include <cstring>

// 1 mb in kb
constexpr size_t one_mb_size {1024 * 1024};
// Try to request up to 1MB of memory
constexpr size_t oom_buf_size {20};

int main()
{
    using namespace std::chrono_literals;

    std::cout << "Test oom application started, expected allocated memory size:" << oom_buf_size << std::endl;
    std::vector<char*> blocks_list;

    for(int i = 0; i < oom_buf_size;i++)
    {
        char* buff = new char[one_mb_size];
        std::memset(buff, 's', one_mb_size);
        blocks_list.push_back(buff);
        // That is the goal to never free memory
        // delete [] buff;
        std::cout << "Allocated " << i + 1 << " megabites" << std::endl;
        std::this_thread::sleep_for(1s);
    }
    
    std::cout << "Test oom application ended" << std::endl;
    return 0;
}